# Jolt for Visual Studio Code

Syntax highlighting and Language Server (`jolt lsp`) support for `.jt` files:

- Live syntax, type, ownership, and freestanding diagnostics
- Hover type & function signature inspection
- Go to definition (same file and across local imports)
- Find all references and rename symbol
- Quick-fix code actions for compiler diagnostics
- Document outline (`textDocument/documentSymbol`) and workspace symbol search (`workspace/symbol`)
- Document formatting (`jolt fmt`)
- Completions (`std/*` imports, object/class fields & methods, locals, keywords)

## Setup

1. Install `jolt` and ensure it is on your `PATH` (or set `"jolt.server.path"` in VS Code Settings). Set `"jolt.stdDir"` if `lib/std` is not next to the binary.
2. Symlink or copy `editors/vscode` into `~/.vscode/extensions/jolt` (no `npm install` or build step required).
3. Reload VS Code and open any `.jt` file.
