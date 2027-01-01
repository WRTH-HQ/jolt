![Jolt for Visual Studio Code](banner.jpg)

# Jolt for Visual Studio Code

Syntax highlighting, Language Server (`jolt lsp`), tasks, and DWARF debugging support for `.jt` files:

- Live syntax, type, ownership, freestanding, lint, and `@deprecated` diagnostics (with unused/deprecated editor tags)
- Hover type, function signature, deprecation, and `///` doc-comment inspection
- Go to definition (same file and across local imports)
- Find all references and rename symbol
- Preferred quick-fix code actions for compiler diagnostics and stdlib `Noun` auto-imports
- Nested document outline (`textDocument/documentSymbol` with class methods, fields, constructors, and enum members) and workspace symbol search (`workspace/symbol`)
- Document formatting (`jolt fmt`)
- Completions (`std/*` imports, stdlib auto-imports, object/class fields & methods, locals, keywords), signature help, inlay hints, and semantic tokens
- Built-in `jolt` tasks (`build`, `build (release)`, `check`, `test`, `test --check-memory`)
- DWARF debugging via `Jolt: Build & Debug Current File (DWARF)` (CodeLLDB / C/C++) with LLDB/GDB pretty-printers for `string` and arrays (`tools/debug/jolt_lldb.py`, `tools/debug/jolt_gdb.py`)

## Install

1. Install the `jolt` compiler (see [jolt-lang.dev](https://jolt-lang.dev) or [WRTH-HQ/jolt](https://github.com/WRTH-HQ/jolt)) and ensure `jolt` is on your `PATH` (or set `"jolt.server.path"` in VS Code Settings). Set `"jolt.stdDir"` only if `lib/std` is not next to the binary.
2. Install this extension from the **Visual Studio Marketplace** (`wckd.jolt`):

```bash
code --install-extension wckd.jolt
```

You can also download `jolt-vscode.vsix` from any [GitHub Release](https://github.com/WRTH-HQ/jolt/releases) and install it with `code --install-extension jolt-vscode.vsix`, or symlink `editors/vscode` into `~/.vscode/extensions/jolt` when developing locally (no `npm install` or build step required).

3. Open any `.jt` file — syntax highlighting activates immediately and the extension starts `jolt lsp` automatically in the background.

## Debugging (DWARF)

Debug builds (`jolt build <file> -o <out>`, without `--release`) emit full DWARF v5 debug info (`lldb` and `gdb` compatible).

- **One-click in VS Code:** Install [CodeLLDB](https://marketplace.visualstudio.com/items?itemName=vadimcn.vscode-lldb) (`vadimcn.vscode-lldb`) or [C/C++](https://marketplace.visualstudio.com/items?itemName=ms-vscode.cpptools) (`ms-vscode.cpptools`), open a `.jt` file, and run **Jolt: Build & Debug Current File (DWARF)** from the Command Palette.
- **Custom `.vscode/launch.json`:**

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Debug Jolt (CodeLLDB)",
      "type": "lldb",
      "request": "launch",
      "program": "${workspaceFolder}/build/app",
      "cwd": "${workspaceFolder}",
      "preLaunchTask": "jolt: build"
    }
  ]
}
```

- **Terminal:** `jolt build main.jt -o build/app && lldb ./build/app` (or `gdb ./build/app`).
