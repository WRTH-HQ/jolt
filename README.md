<p align="center">
  <img src="website/assets/logo.svg" width="84" height="84" alt="Jolt logo" />
</p>

<h1 align="center">Jolt</h1>

<p align="center">
  TypeScript syntax. Native speed.
</p>

<p align="center">
  <a href="docs/tutorials/01-first-program.md">Tutorials</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="docs/reference/std/README.md">Stdlib</a> ·
  <a href="examples/">Examples</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Jolt is a self-hosted compiled language with TypeScript syntax, LLVM 21 native codegen, and compiler-inferred ownership. There is no garbage collector, no runtime VM, and no lifetime annotations.

## Install

Linux / macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.sh | bash
```

Windows (PowerShell):

```powershell
powershell -c "irm https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.ps1 | iex"
```

Linux and Windows releases bundle LLVM and LLD. macOS uses Xcode Command Line Tools (`xcode-select --install`).

VS Code extension (syntax highlighting + `jolt lsp`):

```bash
code --install-extension wrth-hq.jolt
```

## Example

```ts
import { Fs } from "std/fs";
import { Os } from "std/os";

type Entry = { word: string; count: number };

function countWords(text: string): Map<string, number> {
  const counts = new Map<string, number>();
  for (const line of text.split("\n")) {
    for (const word of line.toLowerCase().split(" ")) {
      if (word === "") continue;
      counts.set(word, (counts.get(word) ?? 0) + 1);
    }
  }
  return counts;
}

function main(): Result<void, Error> {
  const path = Os.args().at(0) ?? "README.md";
  const text = try Fs.readText(path);

  const entries: Entry[] = [];
  for (const [word, count] of countWords(text)) {
    entries.push({ word, count });
  }
  entries.sort((a, b) => b.count - a.count);

  for (const e of entries.slice(0, 10)) {
    console.log(`${e.count}\t${e.word}`);
  }
  return Ok();
}
```

```bash
jolt run examples/words.jt README.md
jolt build --release examples/words.jt -o words
```

## Documentation

- [Tutorials](docs/tutorials/01-first-program.md): hands-on lessons from your first binary to a concurrent web service
- [How-to Guides](docs/how-to/http-and-networking.md): practical recipes for HTTP, files/JSON, testing, packages, cross-compilation, optimization, and freestanding builds
- [Reference](docs/reference/syntax.md) and [Standard Library](docs/reference/std/README.md): syntax, types, attributes, CLI manual, and all 20 built-in `std/*` modules
- [Explanation](docs/explanation/memory-and-ownership.md): ownership, errors, multi-core concurrency, coming from TypeScript, and design decisions
- [Examples](examples/) and [VS Code extension](editors/vscode)

## Building from source

Requires LLVM 21 (`llvm-21-dev`, `libzstd-dev`), a C linker, and an existing `jolt` binary (`build/jolt` or `JOLT=/path/to/jolt`):

```bash
make build
make test
```

Run `make bootstrap` to verify Stage 2 and Stage 3 self-compilation match byte for byte.

## License

[MIT](LICENSE)
