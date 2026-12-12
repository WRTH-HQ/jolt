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
                            ("referencesProvider", Json::Bool(true)),
                            ("renameProvider", Json::Bool(true)),
                            ("codeActionProvider", Json::Bool(true)),
                            ("documentSymbolProvider", Json::Bool(true)),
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
            "textDocument/references" => {
                let include_decl = params
                    .and_then(|p| p.get("context"))
                    .and_then(|c| c.get("includeDeclaration"))
                    .and_then(|v| match v {
                        Json::Bool(b) => Some(*b),
                        _ => None,
                    })
                    .unwrap_or(true);
                let locations = params
                    .and_then(|p| self.doc_position(p))
                    .and_then(|(doc, offset)| {
                        let analyzed = doc.analysis.as_ref()?;
                        Some(analysis::references(
                            &doc.path,
                            &doc.text,
                            analyzed,
                            offset,
                            include_decl,
                        ))
                    })
                    .unwrap_or_default();
                if let Some(id) = id {
                    write_response(writer, id, Json::Array(locations))?;
                }
            }
            "textDocument/rename" => {
                let new_name = params
                    .and_then(|p| p.get("newName"))
                    .and_then(Json::as_str)
                    .unwrap_or("");
                let result = params
                    .and_then(|p| self.doc_position(p))
                    .and_then(|(doc, offset)| {
                        let analyzed = doc.analysis.as_ref()?;
                        analysis::rename(&doc.path, &doc.text, analyzed, offset, new_name)
                    })
                    .unwrap_or(Json::Null);
                if let Some(id) = id {
                    write_response(writer, id, result)?;
                }
            }
            "textDocument/codeAction" => {
                let actions = params
                    .and_then(|p| {
                        let uri = p.get("textDocument")?.get("uri")?.as_str()?;
                        let doc = self.documents.get(uri)?;
                        let analyzed = doc.analysis.as_ref()?;
                        let range = p.get("range")?;
                        let start = range.get("start")?;
                        let end = range.get("end")?;
                        let start_off = position_to_offset(
                            &doc.text,
                            start.get("line")?.as_u64()? as u32,
                            start.get("character")?.as_u64()? as u32,
                        );
                        let end_off = position_to_offset(
                            &doc.text,
                            end.get("line")?.as_u64()? as u32,
                            end.get("character")?.as_u64()? as u32,
                        );
                        Some(analysis::code_actions(
                            uri, &doc.text, analyzed, start_off, end_off,
                        ))
                    })
                    .unwrap_or_default();
                if let Some(id) = id {
                    write_response(writer, id, Json::Array(actions))?;
                }
            }
            "textDocument/documentSymbol" => {
                let symbols = params
                    .and_then(|p| p.get("textDocument")?.get("uri")?.as_str())
                    .and_then(|uri| self.documents.get(uri))
                    .and_then(|doc| {
                        let analyzed = doc.analysis.as_ref()?;
                        Some(analysis::document_symbols(&doc.text, analyzed))
                    })
                    .unwrap_or_default();
                if let Some(id) = id {
                    write_response(writer, id, Json::Array(symbols))?;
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

    #[test]
    fn lsp_references_rename_symbols_and_code_actions() {
        let mut input = Vec::new();
        let uri = "file:///tmp/jolt_lsp_refs.jt";
        let source = "function double(n: number): number {\n  return n * 2;\n}\n\nfunction main() {\n  const a = double(3);\n  const b = double(4);\n  console.log(a + b);\n}\n";

        let mut push = |msg: Json| write_message(&mut input, &msg).expect("write");
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(1.0)),
            ("method", Json::String("initialize".to_owned())),
            ("params", Json::obj(vec![])),
        ]));
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didOpen".to_owned())),
            (
                "params",
                Json::obj(vec![(
                    "textDocument",
                    Json::obj(vec![
                        ("uri", Json::String(uri.to_owned())),
                        ("languageId", Json::String("jolt".to_owned())),
                        ("version", Json::Number(1.0)),
                        ("text", Json::String(source.to_owned())),
                    ]),
                )]),
            ),
        ]));
        // References for `double` on line 0, col 10 (declaration + 2 calls = 3)
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(2.0)),
            ("method", Json::String("textDocument/references".to_owned())),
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
                            ("character", Json::Number(10.0)),
                        ]),
                    ),
                    (
                        "context",
                        Json::obj(vec![("includeDeclaration", Json::Bool(true))]),
                    ),
                ]),
            ),
        ]));
        // Rename `double` -> `twice`
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(3.0)),
            ("method", Json::String("textDocument/rename".to_owned())),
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
                            ("character", Json::Number(13.0)),
                        ]),
                    ),
                    ("newName", Json::String("twice".to_owned())),
                ]),
            ),
        ]));
        // Document symbols
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(4.0)),
            (
                "method",
                Json::String("textDocument/documentSymbol".to_owned()),
            ),
            (
                "params",
                Json::obj(vec![(
                    "textDocument",
                    Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                )]),
            ),
        ]));
        // Trigger a quick-fix diagnostic (used-after-move offers `.clone()` edit)
        let moved_src = "type User = { name: string };\nfunction main() {\n  const u: User = { name: \"a\" };\n  const users: User[] = [];\n  users.push(u);\n  console.log(u.name);\n}\n";
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("textDocument/didChange".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![
                            ("uri", Json::String(uri.to_owned())),
                            ("version", Json::Number(2.0)),
                        ]),
                    ),
                    (
                        "contentChanges",
                        Json::Array(vec![Json::obj(vec![(
                            "text",
                            Json::String(moved_src.to_owned()),
                        )])]),
                    ),
                ]),
            ),
        ]));
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("id", Json::Number(5.0)),
            ("method", Json::String("textDocument/codeAction".to_owned())),
            (
                "params",
                Json::obj(vec![
                    (
                        "textDocument",
                        Json::obj(vec![("uri", Json::String(uri.to_owned()))]),
                    ),
                    (
                        "range",
                        Json::obj(vec![
                            (
                                "start",
                                Json::obj(vec![
                                    ("line", Json::Number(5.0)),
                                    ("character", Json::Number(0.0)),
                                ]),
                            ),
                            (
                                "end",
                                Json::obj(vec![
                                    ("line", Json::Number(5.0)),
                                    ("character", Json::Number(25.0)),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]));
        push(Json::obj(vec![
            ("jsonrpc", Json::String("2.0".to_owned())),
            ("method", Json::String("exit".to_owned())),
        ]));

        let mut reader = std::io::BufReader::new(Cursor::new(input));
        let mut output = Vec::new();
        serve(&mut reader, &mut output).expect("serve");
        let messages = collect_messages(&output);

        let refs = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(2.0)))
            .expect("refs")
            .get("result")
            .and_then(Json::as_array)
            .expect("ref list");
        assert_eq!(refs.len(), 3, "expected decl + 2 calls for `double`");

        let renamed = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(3.0)))
            .expect("rename")
            .get("result")
            .and_then(|r| r.get("changes"))
            .and_then(|c| c.get(uri))
            .and_then(Json::as_array)
            .expect("rename edits");
        assert_eq!(renamed.len(), 3);
        assert!(
            renamed
                .iter()
                .all(|e| e.get("newText").and_then(Json::as_str) == Some("twice"))
        );

        let syms = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(4.0)))
            .expect("symbols")
            .get("result")
            .and_then(Json::as_array)
            .expect("symbol list");
        assert_eq!(syms.len(), 2);

        let actions = messages
            .iter()
            .find(|m| m.get("id") == Some(&Json::Number(5.0)))
            .expect("codeAction")
            .get("result")
            .and_then(Json::as_array)
            .expect("actions");
        assert!(
            !actions.is_empty(),
            "expected quick-fix codeAction for used-after-move"
        );
    }
}
