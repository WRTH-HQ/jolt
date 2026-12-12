//! Language Server Protocol server for Jolt (`jolt lsp`).
//!
//! Runs over stdio JSON-RPC with zero LLVM dependency.

mod analysis;
mod json;
mod protocol;

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;

use jolt_sema::pipeline::Analysis;

use crate::json::Json;
use crate::protocol::{position_to_offset, read_message, uri_to_path, write_message};

/// Runs the Jolt LSP server on stdin/stdout until the client exits.
pub fn run() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    let _ = serve(&mut reader, &mut writer);
}

struct Document {
    path: PathBuf,
    text: String,
    analysis: Option<Analysis>,
}

struct Server {
    documents: HashMap<String, Document>,
    shutdown: bool,
}

impl Server {
    fn new() -> Self {
        Self {
            documents: HashMap::new(),
            shutdown: false,
        }
    }

    fn update_document(
        &mut self,
        uri: String,
        text: String,
        writer: &mut impl Write,
    ) -> io::Result<()> {
        let path = uri_to_path(&uri);
        let analyzed = analysis::analyze_document(&path, &text);
        let diagnostics = match &analyzed {
            Some(a) => analysis::diagnostics_json(&text, a),
            None => Vec::new(),
        };
        self.documents.insert(
            uri.clone(),
            Document {
                path,
                text,
                analysis: analyzed,
            },
        );
        let notification = Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            (
                "method",
                Json::String("textDocument/publishDiagnostics".to_owned()),
            ),
            (
                "params",
                Json::obj(vec![
                    ("uri", Json::String(uri)),
                    ("diagnostics", Json::Array(diagnostics)),
                ]),
            ),
        ]);
        write_message(writer, &notification)
    }

    fn handle_message(&mut self, msg: Json, writer: &mut impl Write) -> io::Result<bool> {
        let method = msg.get("method").and_then(Json::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params");

        match method {
            "initialize" => {
                let result = Json::obj(vec![
                    (
                        "capabilities",
                        Json::obj(vec![
                            ("textDocumentSync", Json::Number(1.0)),
                            ("hoverProvider", Json::Bool(true)),
                            ("definitionProvider", Json::Bool(true)),
                            ("documentFormattingProvider", Json::Bool(true)),
                            (
                                "completionProvider",
                                Json::obj(vec![(
                                    "triggerCharacters",
                                    Json::Array(vec![
                                        Json::String(".".to_owned()),
                                        Json::String("/".to_owned()),
                                    ]),
                                )]),
                            ),
                        ]),
                    ),
                    (
                        "serverInfo",
                        Json::obj(vec![
                            ("name", Json::String("jolt-lsp".to_owned())),
                            (
                                "version",
                                Json::String(env!("CARGO_PKG_VERSION").to_owned()),
                            ),
                        ]),
                    ),
                ]);
                if let Some(id) = id {
                    write_response(writer, id, result)?;
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown = true;
                if let Some(id) = id {
                    write_response(writer, id, Json::Null)?;
                }
            }
            "exit" => return Ok(false),
            "textDocument/didOpen" => {
                if let Some(doc) = params.and_then(|p| p.get("textDocument"))
                    && let (Some(uri), Some(text)) = (
                        doc.get("uri").and_then(Json::as_str),
                        doc.get("text").and_then(Json::as_str),
                    )
                {
                    self.update_document(uri.to_owned(), text.to_owned(), writer)?;
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|d| d.get("uri"))
                    .and_then(Json::as_str)
                    && let Some(changes) = params
                        .and_then(|p| p.get("contentChanges"))
                        .and_then(Json::as_array)
                    && let Some(text) = changes
                        .last()
                        .and_then(|c| c.get("text"))
                        .and_then(Json::as_str)
                {
                    self.update_document(uri.to_owned(), text.to_owned(), writer)?;
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|d| d.get("uri"))
                    .and_then(Json::as_str)
                    && let Some(text) = params
                        .and_then(|p| p.get("text"))
                        .and_then(Json::as_str)
                        .map(str::to_owned)
                        .or_else(|| self.documents.get(uri).map(|d| d.text.clone()))
                {
                    self.update_document(uri.to_owned(), text, writer)?;
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|d| d.get("uri"))
                    .and_then(Json::as_str)
                {
                    self.documents.remove(uri);
                    let clear = Json::obj(vec![
                        ("jsonrpc", Json::String("2.0".to_owned())),
                        (
                            "method",
                            Json::String("textDocument/publishDiagnostics".to_owned()),
                        ),
                        (
                            "params",
                            Json::obj(vec![
                                ("uri", Json::String(uri.to_owned())),
                                ("diagnostics", Json::Array(Vec::new())),
                            ]),
                        ),
                    ]);
                    write_message(writer, &clear)?;
                }
            }
            "textDocument/hover" => {
                let result = params
                    .and_then(|p| self.doc_position(p))
                    .and_then(|(doc, offset)| {
                        let analyzed = doc.analysis.as_ref()?;
                        analysis::hover(&doc.text, analyzed, offset)
                    })
                    .unwrap_or(Json::Null);
                if let Some(id) = id {
                    write_response(writer, id, result)?;
                }
            }
            "textDocument/definition" => {
                let result = params
                    .and_then(|p| self.doc_position(p))
                    .and_then(|(doc, offset)| {
                        let analyzed = doc.analysis.as_ref()?;
                        analysis::definition(&doc.path, &doc.text, analyzed, offset)
                    })
                    .unwrap_or(Json::Null);
                if let Some(id) = id {
                    write_response(writer, id, result)?;
                }
            }
            "textDocument/formatting" => {
                let result = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|d| d.get("uri"))
                    .and_then(Json::as_str)
                    .and_then(|uri| self.documents.get(uri))
                    .and_then(|doc| analysis::formatting(&doc.path, &doc.text))
                    .map(Json::Array)
                    .unwrap_or(Json::Null);
                if let Some(id) = id {
                    write_response(writer, id, result)?;
                }
            }
            "textDocument/completion" => {
                let items = params
                    .and_then(|p| self.doc_position(p))
                    .map(|(doc, offset)| {
                        analysis::completions(&doc.text, doc.analysis.as_ref(), offset)
                    })
                    .unwrap_or_default();
                if let Some(id) = id {
                    write_response(writer, id, Json::Array(items))?;
                }
            }
            _ => {
                if let Some(id) = id {
                    write_response(writer, id, Json::Null)?;
                }
            }
        }
        Ok(true)
    }

    fn doc_position(&self, params: &Json) -> Option<(&Document, u32)> {
        let uri = params.get("textDocument")?.get("uri")?.as_str()?;
        let pos = params.get("position")?;
        let line = pos.get("line")?.as_u64()? as u32;
        let character = pos.get("character")?.as_u64()? as u32;
        let doc = self.documents.get(uri)?;
        let offset = position_to_offset(&doc.text, line, character);
        Some((doc, offset))
    }
}

fn write_response(writer: &mut impl Write, id: Json, result: Json) -> io::Result<()> {
    let response = Json::obj(vec![
        ("jsonrpc", Json::String("2.0".to_owned())),
        ("id", id),
        ("result", result),
    ]);
    write_message(writer, &response)
}

pub(crate) fn serve(reader: &mut impl BufRead, writer: &mut impl Write) -> io::Result<()> {
    let mut server = Server::new();
    while let Some(msg) = read_message(reader)? {
        if !server.handle_message(msg, writer)? {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use crate::json::Json;
    use crate::protocol::{read_message, write_message};
    use crate::serve;

    fn frame(msg: &Json) -> Vec<u8> {
        let mut buf = Vec::new();
        write_message(&mut buf, msg).expect("frame message");
        buf
    }

    fn collect_messages(bytes: &[u8]) -> Vec<Json> {
        let mut cursor = Cursor::new(bytes);
        let mut out = Vec::new();
        while let Ok(Some(msg)) = read_message(&mut cursor) {
            out.push(msg);
        }
        out
    }

    #[test]
    fn lsp_lifecycle_diagnostics_hover_definition_format_and_completion() {
        let uri = "file:///tmp/jolt_lsp_test.jt";
        let code = "function add(a: number, b: number): number {\n  return a + b;\n}\n\nfunction main() {\n  const total = add(1, 2);\n  console.log(total);\n}\n";

        let mut input = Vec::new();
        // 1. initialize
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(1.0)),
            ("method", Json::String("initialize".to_owned())),
            ("params", Json::obj(vec![])),
        ])));
        // 2. didOpen (valid code)
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didOpen".to_owned())),
            (
                "params",
                Json::obj(vec![(
                    "textDocument",
                    Json::obj(vec![
                        ("uri", Json::String(uri.to_owned())),
                        ("text", Json::String(code.to_owned())),
                    ]),
                )]),
            ),
        ])));
        // 3. hover on `total` at line 5, col 9
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(2.0)),
            ("method", Json::String("textDocument/hover".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "position",
                        Json::obj(vec![
                            ("line", Json::Number(5.0)),
                            ("character", Json::Number(9.0)),
                        ]),
                    ),
                ]),
            ),
        ])));
        // 4. go-to-definition on `add` call at line 5, col 17
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(3.0)),
            ("method", Json::String("textDocument/definition".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "position",
                        Json::obj(vec![
                            ("line", Json::Number(5.0)),
                            ("character", Json::Number(17.0)),
                        ]),
                    ),
                ]),
            ),
        ])));
        // 5. didChange with type error
        let broken = "function main() {\n  const x: number = \"oops\";\n}\n";
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didChange".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "contentChanges",
                        Json::Array(vec![Json::obj(vec![(
                            "text",
                            Json::String(broken.to_owned()),
                        )])]),
                    ),
                ]),
            ),
        ])));
        // 6. formatting on unformatted code
        let messy = "function main(){const x=1;console.log(x);}\n";
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didChange".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "contentChanges",
                        Json::Array(vec![Json::obj(vec![(
                            "text",
                            Json::String(messy.to_owned()),
                        )])]),
                    ),
                ]),
            ),
        ])));
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(4.0)),
            ("method", Json::String("textDocument/formatting".to_owned())),
            (
                "params",
                Json::obj(vec![(
                    "textDocument",
                    Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                )]),
            ),
        ])));
        // 7. std import completion
        let importing = "import { } from \"std/\n";
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didChange".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "contentChanges",
                        Json::Array(vec![Json::obj(vec![(
                            "text",
                            Json::String(importing.to_owned()),
                        )])]),
                    ),
                ]),
            ),
        ])));
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(5.0)),
            ("method", Json::String("textDocument/completion".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "position",
                        Json::obj(vec![
                            ("line", Json::Number(0.0)),
                            ("character", Json::Number(21.0)),
                        ]),
                    ),
                ]),
            ),
        ])));
        // 8. shutdown + exit
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(6.0)),
            ("method", Json::String("shutdown".to_owned())),
        ])));
        input.extend(frame(&Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("exit".to_owned())),
        ])));

        let mut reader = Cursor::new(input);
        let mut output = Vec::new();
        serve(&mut reader, &mut output).expect("serve lsp");

        let messages = collect_messages(&output);
        // Check initialize response
        let init = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(1.0)))
            .expect("init");
        assert!(
            init.get("result")
                .and_then(|r| r.get("capabilities"))
                .is_some()
        );

        // Check hover on `total` shows `const total: number`
        let hover = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(2.0)))
            .expect("hover");
        let hover_val = hover
            .get("result")
            .and_then(|r| r.get("contents"))
            .and_then(|c| c.get("value"))
            .and_then(Json::as_str)
            .expect("hover text");
        assert!(
            hover_val.contains("const total: number"),
            "got: {hover_val}"
        );

        // Check go-to-definition on `add` jumps to line 0
        let def = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(3.0)))
            .expect("def");
        let def_line = def
            .get("result")
            .and_then(|r| r.get("range"))
            .and_then(|r| r.get("start"))
            .and_then(|s| s.get("line"))
            .and_then(Json::as_u64);
        assert_eq!(def_line, Some(0));

        // Check broken code published a type-mismatch diagnostic
        let has_type_error = messages.iter().any(|m| {
            m.get("method").and_then(Json::as_str) == Some("textDocument/publishDiagnostics")
                && m.get("params")
                    .and_then(|p| p.get("diagnostics"))
                    .and_then(Json::as_array)
                    .is_some_and(|ds| {
                        ds.iter()
                            .any(|d| d.get("code").and_then(Json::as_str) == Some("type-mismatch"))
                    })
        });
        assert!(has_type_error, "expected type-mismatch diagnostic");

        // Check formatting returned a formatted edit
        let fmt = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(4.0)))
            .expect("fmt");
        let edits = fmt.get("result").and_then(Json::as_array).expect("edits");
        assert_eq!(edits.len(), 1);
        let new_text = edits[0]
            .get("newText")
            .and_then(Json::as_str)
            .expect("newText");
        assert!(new_text.contains("const x = 1;"));

        // Check std/ completions include std/json and std/net
        let comp = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(5.0)))
            .expect("comp");
        let items = comp.get("result").and_then(Json::as_array).expect("items");
        assert!(
            items
                .iter()
                .any(|i| i.get("label").and_then(Json::as_str) == Some("std/json"))
        );
        assert!(
            items
                .iter()
                .any(|i| i.get("label").and_then(Json::as_str) == Some("std/net"))
        );
    }
}
