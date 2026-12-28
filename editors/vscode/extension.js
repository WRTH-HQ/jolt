// Zero-dependency VS Code extension that launches `jolt lsp` over stdio and
// bridges diagnostics, hover, go-to-definition, formatting, and completions.

const vscode = require("vscode");
const path = require("path");
const fs = require("fs");
const { spawn, execFile } = require("child_process");

class JoltLspClient {
  constructor(command, args, output, env) {
    this.command = command;
    this.args = args;
    this.output = output;
    this.env = env || process.env;
    this.proc = null;
    this.nextId = 1;
    this.pending = new Map();
    this.buffer = Buffer.alloc(0);
    this.diagnostics = vscode.languages.createDiagnosticCollection("jolt");
  }

  start() {
    this.proc = spawn(this.command, this.args, {
      stdio: ["pipe", "pipe", "pipe"],
      env: this.env,
    });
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
        if (Array.isArray(d.tags) && d.tags.length > 0) {
          diag.tags = d.tags
            .map((t) =>
              t === 1
                ? vscode.DiagnosticTag.Unnecessary
                : t === 2
                ? vscode.DiagnosticTag.Deprecated
                : null
            )
            .filter((t) => t !== null);
        }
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

function toSymbolKind(k) {
  const map = {
    5: vscode.SymbolKind.Class,
    6: vscode.SymbolKind.Method,
    8: vscode.SymbolKind.Field,
    9: vscode.SymbolKind.Constructor,
    10: vscode.SymbolKind.Enum,
    11: vscode.SymbolKind.Interface,
    12: vscode.SymbolKind.Function,
    13: vscode.SymbolKind.Variable,
    14: vscode.SymbolKind.Constant,
    22: vscode.SymbolKind.EnumMember,
    26: vscode.SymbolKind.TypeParameter,
  };
  return map[k] ?? vscode.SymbolKind.Variable;
}

function toDocumentSymbol(s) {
  const sym = new vscode.DocumentSymbol(
    s.name,
    s.detail || "",
    toSymbolKind(s.kind),
    toVscodeRange(s.range),
    toVscodeRange(s.selectionRange || s.range)
  );
  if (Array.isArray(s.children) && s.children.length > 0) {
    sym.children = s.children.map(toDocumentSymbol);
  }
  return sym;
}

function toWorkspaceEdit(res) {
  if (!res || !res.changes) return null;
  const edit = new vscode.WorkspaceEdit();
  for (const [uriStr, edits] of Object.entries(res.changes)) {
    const uri = vscode.Uri.parse(uriStr);
    for (const e of edits) {
      edit.replace(uri, toVscodeRange(e.range), e.newText);
    }
  }
  return edit;
}

function buildJoltTask(definition, label, serverPath, env, scope) {
  const args = [definition.command];
  if (definition.release) args.push("--release");
  if (Array.isArray(definition.args)) args.push(...definition.args);
  if (definition.file) args.push(definition.file);
  if (definition.output) args.push("-o", definition.output);
  const exec = new vscode.ProcessExecution(serverPath, args, { env });
  const task = new vscode.Task(definition, scope, label, "jolt", exec);
  if (definition.command === "build") task.group = vscode.TaskGroup.Build;
  if (definition.command === "test") task.group = vscode.TaskGroup.Test;
  return task;
}

function registerTasksAndDebug(context, serverPath, env, output) {
  const provider = {
    provideTasks() {
      const folder = vscode.workspace.workspaceFolders?.[0];
      if (!folder) return [];
      const activeFile =
        vscode.window.activeTextEditor?.document?.languageId === "jolt"
          ? vscode.window.activeTextEditor.document.uri.fsPath
          : undefined;
      const targetFile = activeFile || "main.jt";
      const outBin = path.join(folder.uri.fsPath, "build", "app");
      return [
        buildJoltTask(
          { type: "jolt", command: "build", file: targetFile, output: outBin },
          "build",
          serverPath,
          env,
          folder
        ),
        buildJoltTask(
          { type: "jolt", command: "build", release: true, file: targetFile, output: outBin },
          "build (release)",
          serverPath,
          env,
          folder
        ),
        buildJoltTask(
          { type: "jolt", command: "check", file: targetFile },
          "check",
          serverPath,
          env,
          folder
        ),
        buildJoltTask(
          { type: "jolt", command: "test" },
          "test",
          serverPath,
          env,
          folder
        ),
        buildJoltTask(
          { type: "jolt", command: "test", args: ["--check-memory"] },
          "test (--check-memory)",
          serverPath,
          env,
          folder
        ),
      ];
    },
    resolveTask(task) {
      const def = task.definition;
      if (!def || def.type !== "jolt" || !def.command) return undefined;
      const scope = task.scope || vscode.TaskScope.Workspace;
      return buildJoltTask(def, task.name || def.command, serverPath, env, scope);
    },
  };

  const debugCmd = vscode.commands.registerCommand("jolt.debugCurrentFile", async () => {
    const editor = vscode.window.activeTextEditor;
    if (!editor || editor.document.languageId !== "jolt") {
      vscode.window.showWarningMessage("Open a `.jt` file to debug with Jolt.");
      return;
    }
    await editor.document.save();
    const filePath = editor.document.uri.fsPath;
    const folder = vscode.workspace.getWorkspaceFolder(editor.document.uri);
    const cwd = folder ? folder.uri.fsPath : path.dirname(filePath);
    const buildDir = path.join(cwd, "build");
    fs.mkdirSync(buildDir, { recursive: true });
    const baseName = path.basename(filePath, ".jt");
    const ext = process.platform === "win32" ? ".exe" : "";
    const outBin = path.join(buildDir, `${baseName}.debug${ext}`);

    const buildOk = await new Promise((resolve) => {
      execFile(serverPath, ["build", filePath, "-o", outBin], { cwd, env }, (err, stdout, stderr) => {
        if (stdout) output.append(stdout);
        if (stderr) output.append(stderr);
        if (err) {
          output.show(true);
          vscode.window.showErrorMessage(`Jolt debug build failed: ${err.message}`);
          resolve(false);
          return;
        }
        resolve(true);
      });
    });
    if (!buildOk) return;

    const hasCodeLldb = Boolean(vscode.extensions.getExtension("vadimcn.vscode-lldb"));
    const hasCppTools = Boolean(vscode.extensions.getExtension("ms-vscode.cpptools"));
    if (!hasCodeLldb && !hasCppTools) {
      vscode.window.showInformationMessage(
        `Built DWARF debug binary at ${outBin}. Install CodeLLDB (vadimcn.vscode-lldb) or C/C++ (ms-vscode.cpptools) for in-editor debugging.`
      );
      return;
    }
    const lldbScript = [
      path.join(cwd, "tools", "debug", "jolt_lldb.py"),
      path.join(__dirname, "..", "..", "tools", "debug", "jolt_lldb.py"),
    ].find((p) => fs.existsSync(p));
    const gdbScript = [
      path.join(cwd, "tools", "debug", "jolt_gdb.py"),
      path.join(__dirname, "..", "..", "tools", "debug", "jolt_gdb.py"),
    ].find((p) => fs.existsSync(p));
    const debugConfig = hasCodeLldb
      ? {
          name: `Debug ${baseName}`,
          type: "lldb",
          request: "launch",
          program: outBin,
          cwd,
          ...(lldbScript ? { initCommands: [`command script import "${lldbScript}"`] } : {}),
        }
      : {
          name: `Debug ${baseName}`,
          type: "cppdbg",
          request: "launch",
          program: outBin,
          cwd,
          MIMode: process.platform === "darwin" ? "lldb" : "gdb",
          ...(process.platform !== "darwin" && gdbScript
            ? {
                setupCommands: [
                  {
                    description: "Load Jolt GDB pretty-printers",
                    text: `source ${gdbScript}`,
                    ignoreFailures: true,
                  },
                ],
              }
            : {}),
        };
    await vscode.debug.startDebugging(folder, debugConfig);
  });

  context.subscriptions.push(vscode.tasks.registerTaskProvider("jolt", provider), debugCmd);
}

let client = null;

async function activate(context) {
  const output = vscode.window.createOutputChannel("Jolt Language Server");
  const config = vscode.workspace.getConfiguration("jolt");
  const serverPath = config.get("server.path") || "jolt";
  const stdDir = (config.get("stdDir") || "").trim();
  const env = stdDir ? { ...process.env, JOLT_STD_DIR: stdDir } : process.env;
  registerTasksAndDebug(context, serverPath, env, output);
  client = new JoltLspClient(serverPath, ["lsp"], output, env);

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
    vscode.languages.registerReferenceProvider("jolt", {
      async provideReferences(doc, pos, ctx) {
        const res = await client.request("textDocument/references", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character },
          context: { includeDeclaration: ctx.includeDeclaration },
        });
        if (!Array.isArray(res)) return [];
        return res.map(
          (loc) => new vscode.Location(vscode.Uri.parse(loc.uri), toVscodeRange(loc.range))
        );
      },
    }),
    vscode.languages.registerRenameProvider("jolt", {
      async prepareRename(doc, pos) {
        const res = await client.request("textDocument/prepareRename", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character },
        });
        if (!res || !res.range) return undefined;
        return { range: toVscodeRange(res.range), placeholder: res.placeholder || "" };
      },
      async provideRenameEdits(doc, pos, newName) {
        const res = await client.request("textDocument/rename", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character },
          newName,
        });
        return toWorkspaceEdit(res);
      },
    }),
    vscode.languages.registerCodeActionsProvider("jolt", {
      async provideCodeActions(doc, range) {
        const res = await client.request("textDocument/codeAction", {
          textDocument: { uri: doc.uri.toString() },
          range: {
            start: { line: range.start.line, character: range.start.character },
            end: { line: range.end.line, character: range.end.character },
          },
          context: { diagnostics: [] },
        });
        if (!Array.isArray(res)) return [];
        return res.map((a) => {
          const action = new vscode.CodeAction(
            a.title || "Apply Jolt fix",
            vscode.CodeActionKind.QuickFix
          );
          if (a.isPreferred) action.isPreferred = true;
          if (a.edit) action.edit = toWorkspaceEdit(a.edit);
          return action;
        });
      },
    }),
    vscode.languages.registerDocumentSymbolProvider("jolt", {
      async provideDocumentSymbols(doc) {
        const res = await client.request("textDocument/documentSymbol", {
          textDocument: { uri: doc.uri.toString() },
        });
        if (!Array.isArray(res)) return [];
        return res.map(toDocumentSymbol);
      },
    }),
    vscode.languages.registerWorkspaceSymbolProvider({
      async provideWorkspaceSymbols(query) {
        const res = await client.request("workspace/symbol", { query: query || "" });
        if (!Array.isArray(res)) return [];
        return res.map(
          (s) =>
            new vscode.SymbolInformation(
              s.name,
              toSymbolKind(s.kind),
              s.containerName || "",
              new vscode.Location(
                vscode.Uri.parse(s.location.uri),
                toVscodeRange(s.location.range)
              )
            )
        );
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
            if (i.documentation) {
              item.documentation = new vscode.MarkdownString(
                typeof i.documentation === "string" ? i.documentation : i.documentation.value || ""
              );
            }
            if (Array.isArray(i.additionalTextEdits) && i.additionalTextEdits.length > 0) {
              item.additionalTextEdits = i.additionalTextEdits.map((e) =>
                vscode.TextEdit.replace(toVscodeRange(e.range), e.newText)
              );
            }
            return item;
          });
        },
      },
      ".",
      "/"
    ),
    vscode.languages.registerSignatureHelpProvider(
      "jolt",
      {
        async provideSignatureHelp(doc, pos) {
          const res = await client.request("textDocument/signatureHelp", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: pos.line, character: pos.character },
          });
          if (!res || !Array.isArray(res.signatures) || res.signatures.length === 0) {
            return undefined;
          }
          const help = new vscode.SignatureHelp();
          help.activeSignature = res.activeSignature || 0;
          help.activeParameter = res.activeParameter || 0;
          help.signatures = res.signatures.map((s) => {
            const info = new vscode.SignatureInformation(s.label);
            info.parameters = (s.parameters || []).map(
              (p) => new vscode.ParameterInformation(p.label)
            );
            return info;
          });
          return help;
        },
      },
      "(",
      ","
    ),
    vscode.languages.registerInlayHintsProvider("jolt", {
      async provideInlayHints(doc, range) {
        const res = await client.request("textDocument/inlayHint", {
          textDocument: { uri: doc.uri.toString() },
          range: {
            start: { line: range.start.line, character: range.start.character },
            end: { line: range.end.line, character: range.end.character },
          },
        });
        if (!Array.isArray(res)) return [];
        return res.map((h) => {
          const pos = new vscode.Position(h.position.line, h.position.character);
          const hint = new vscode.InlayHint(pos, h.label, vscode.InlayHintKind.Type);
          hint.paddingLeft = Boolean(h.paddingLeft);
          hint.paddingRight = Boolean(h.paddingRight);
          return hint;
        });
      },
    }),
    vscode.languages.registerDocumentSemanticTokensProvider(
      "jolt",
      {
        async provideDocumentSemanticTokens(doc) {
          const res = await client.request("textDocument/semanticTokens/full", {
            textDocument: { uri: doc.uri.toString() },
          });
          if (!res || !Array.isArray(res.data)) return undefined;
          return new vscode.SemanticTokens(new Uint32Array(res.data));
        },
      },
      new vscode.SemanticTokensLegend(
        ["function", "class", "interface", "enum", "type", "variable", "parameter"],
        []
      )
    )
  );
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
