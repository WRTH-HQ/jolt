// Zero-dependency VS Code extension that launches `jolt lsp` over stdio and
// bridges diagnostics, hover, go-to-definition, formatting, and completions.

const vscode = require("vscode");
const { spawn } = require("child_process");

class JoltLspClient {
  constructor(command, args, output) {
    this.command = command;
    this.args = args;
    this.output = output;
    this.proc = null;
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = Buffer.alloc(0);
    this.diagnostics = vscode.languages.createDiagnosticCollection("jolt");
  }

  start() {
    this.proc = spawn(this.command, this.args, { stdio: ["pipe", "pipe", "pipe"] });
    this.proc.stdout.on("data", (chunk) => this.onData(chunk));
    this.proc.stderr.on("data", (chunk) => {
      this.output.append(chunk.toString("utf8"));
    });
    this.proc.on("error", (err) => {
      this.output.appendLine(`Failed to start \`${this.command} lsp\`: ${err.message}`);
      vscode.window.showWarningMessage(
        `Jolt language server could not start (${err.message}). Set "jolt.server.path" in Settings.`
      );
    });
    this.proc.on("exit", (code) => {
      for (const { reject } of this.pending.values()) {
        reject(new Error(`jolt lsp exited (${code})`));
      }
      this.pending.clear();
    });

    return this.request("initialize", {
      processId: process.pid,
      rootUri: vscode.workspace.workspaceFolders?.[0]?.uri.toString() ?? null,
      capabilities: {},
    }).then(() => {
      this.notify("initialized", {});
    });
  }

  stop() {
    this.diagnostics.dispose();
    if (!this.proc) return Promise.resolve();
    const proc = this.proc;
    this.proc = null;
    return this.request("shutdown", null)
      .catch(() => {})
      .finally(() => {
        try {
          this.sendRaw({ jsonrpc: "2.0", method: "exit" }, proc);
          proc.kill();
        } catch {}
      });
  }

  sendRaw(payload, target = this.proc) {
    if (!target || !target.stdin || target.stdin.destroyed) return;
    const body = Buffer.from(JSON.stringify(payload), "utf8");
    const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
    target.stdin.write(Buffer.concat([header, body]));
  }

  notify(method, params) {
    this.sendRaw({ jsonrpc: "2.0", method, params });
  }

  request(method, params) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.sendRaw({ jsonrpc: "2.0", id, method, params });
    });
  }

  onData(chunk) {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (true) {
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd === -1) return;
      const header = this.buffer.slice(0, headerEnd).toString("ascii");
      const match = /Content-Length:\s*(\d+)/i.exec(header);
      if (!match) {
        this.buffer = this.buffer.slice(headerEnd + 4);
        continue;
      }
      const length = parseInt(match[1], 10);
      const total = headerEnd + 4 + length;
      if (this.buffer.length < total) return;
      const body = this.buffer.slice(headerEnd + 4, total).toString("utf8");
      this.buffer = this.buffer.slice(total);
      try {
        this.handleMessage(JSON.parse(body));
      } catch (err) {
        this.output.appendLine(`LSP parse error: ${err.message}`);
      }
    }
  }

  handleMessage(msg) {
    if (msg.id !== undefined && this.pending.has(msg.id)) {
      const { resolve, reject } = this.pending.get(msg.id);
      this.pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message || "LSP error"));
      else resolve(msg.result);
      return;
    }
    if (msg.method === "textDocument/publishDiagnostics" && msg.params) {
      const uri = vscode.Uri.parse(msg.params.uri);
      const diags = (msg.params.diagnostics || []).map((d) => {
        const range = toVscodeRange(d.range);
        const severity =
          d.severity === 2
            ? vscode.DiagnosticSeverity.Warning
            : vscode.DiagnosticSeverity.Error;
        const diag = new vscode.Diagnostic(range, d.message, severity);
        diag.source = d.source || "jolt";
        if (d.code) diag.code = d.code;
        return diag;
      });
      this.diagnostics.set(uri, diags);
    }
  }
}

function toVscodeRange(r) {
  return new vscode.Range(
    new vscode.Position(r.start.line, r.start.character),
    new vscode.Position(r.end.line, r.end.character)
  );
}

function toCompletionKind(k) {
  const map = {
    2: vscode.CompletionItemKind.Method,
    3: vscode.CompletionItemKind.Function,
    5: vscode.CompletionItemKind.Field,
    6: vscode.CompletionItemKind.Variable,
    7: vscode.CompletionItemKind.Class,
    8: vscode.CompletionItemKind.Interface,
    9: vscode.CompletionItemKind.Module,
    13: vscode.CompletionItemKind.Enum,
    14: vscode.CompletionItemKind.Keyword,
    22: vscode.CompletionItemKind.Struct,
  };
  return map[k] ?? vscode.CompletionItemKind.Text;
}

let client = null;

async function activate(context) {
  const output = vscode.window.createOutputChannel("Jolt Language Server");
  const config = vscode.workspace.getConfiguration("jolt");
  const serverPath = config.get("server.path") || "jolt";
  client = new JoltLspClient(serverPath, ["lsp"], output);

  try {
    await client.start();
  } catch {
    return;
  }

  const syncOpen = (doc) => {
    if (doc.languageId !== "jolt") return;
    client.notify("textDocument/didOpen", {
      textDocument: {
        uri: doc.uri.toString(),
        languageId: "jolt",
        version: doc.version,
        text: doc.getText(),
      },
    });
  };

  for (const doc of vscode.workspace.textDocuments) {
    syncOpen(doc);
  }

  context.subscriptions.push(
    output,
    vscode.workspace.onDidOpenTextDocument(syncOpen),
    vscode.workspace.onDidChangeTextDocument((e) => {
      if (e.document.languageId !== "jolt") return;
      client.notify("textDocument/didChange", {
        textDocument: { uri: e.document.uri.toString(), version: e.document.version },
        contentChanges: [{ text: e.document.getText() }],
      });
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (doc.languageId !== "jolt") return;
      client.notify("textDocument/didSave", {
        textDocument: { uri: doc.uri.toString() },
        text: doc.getText(),
      });
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId !== "jolt") return;
      client.notify("textDocument/didClose", {
        textDocument: { uri: doc.uri.toString() },
      });
    }),
    vscode.languages.registerHoverProvider("jolt", {
      async provideHover(doc, pos) {
        const res = await client.request("textDocument/hover", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character },
        });
        if (!res || !res.contents) return null;
        const md = new vscode.MarkdownString(res.contents.value || "");
        return new vscode.Hover(md, res.range ? toVscodeRange(res.range) : undefined);
      },
    }),
    vscode.languages.registerDefinitionProvider("jolt", {
      async provideDefinition(doc, pos) {
        const res = await client.request("textDocument/definition", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character },
        });
        if (!res || !res.uri) return null;
        return new vscode.Location(vscode.Uri.parse(res.uri), toVscodeRange(res.range));
      },
    }),
    vscode.languages.registerDocumentFormattingEditProvider("jolt", {
      async provideDocumentFormattingEdits(doc) {
        const res = await client.request("textDocument/formatting", {
          textDocument: { uri: doc.uri.toString() },
        });
        if (!Array.isArray(res)) return [];
        return res.map((e) => vscode.TextEdit.replace(toVscodeRange(e.range), e.newText));
      },
    }),
    vscode.languages.registerCompletionItemProvider(
      "jolt",
      {
        async provideCompletionItems(doc, pos) {
          const res = await client.request("textDocument/completion", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
          });
          if (!Array.isArray(res)) return [];
          return res.map((i) => {
            const item = new vscode.CompletionItem(i.label, toCompletionKind(i.kind));
            if (i.detail) item.detail = i.detail;
            return item;
          });
        },
      },
      ".",
      "/"
    )
  );
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
