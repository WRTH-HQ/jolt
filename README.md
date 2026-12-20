# Jolt

Jolt is a compiled systems programming language (`v0.8.4`) built for people who know TypeScript. It keeps TypeScript's familiar syntax while compiling ahead of time to native machine code through LLVM 21, with no garbage collector and no runtime VM. Memory safety comes from ownership and borrowing, inferred by the compiler without lifetime annotations.

The compiler, runtime core, standard library, formatter, language server, and package manager are written in Jolt and compile themselves. Prebuilt standalone releases bundle LLVM so you do not need to install LLVM separately.

## Installing

On Linux or macOS:

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

On Windows (PowerShell):

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

After installation, check that the toolchain is on your `PATH` with `jolt --version`. Linux and Windows releases bundle LLVM, LLD, and minimal CRT libraries so `jolt run` and `jolt build` work out of the box with no C compiler installed; macOS uses Xcode Command Line Tools (`xcode-select --install`).

## A quick example

The program below reads a file, counts how often each word appears, sorts the entries by frequency, and prints the top ten:

```ts
import { readText, IoError } from "std/fs";
import { args } from "std/os";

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

function main(): Result<void, IoError> {
  const path = args().at(0) ?? "README.md";
  const text = try readText(path);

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

You can run it directly with `jolt run examples/words.jt README.md` or compile an optimized native binary with `jolt build --release examples/words.jt -o words`.

Most of the code reads like ordinary TypeScript. The differences are deliberate: functions that can fail return `Result<T, E>` and propagate errors with `try` instead of throwing exceptions; `slice(0, 10)` returns a zero-copy borrowed view rather than allocating a new array; and every heap allocation made inside `main` is released deterministically when `main` returns, with no garbage collector running behind the scenes.

## Documentation

The [documentation home](docs/README.md) brings together the language guide, the standard library reference, and the tooling manuals.

If you are new to Jolt, start with [Getting Started](docs/getting-started.md), which walks through installing the toolchain, creating a project, and understanding the main differences from TypeScript. From there, the language guide covers [basics](docs/basics.md), [types](docs/types.md), [objects and generics](docs/objects.md), [ownership](docs/ownership.md), [error handling](docs/errors.md), [concurrency](docs/concurrency.md), [low-level programming](docs/low-level.md), and [projects and modules](docs/projects.md).

API documentation for all 16 built-in modules lives in the [standard library reference](docs/std/README.md). For command-line flags, `jolt.json`, lockfiles, and dependency permissions, see the [CLI and package manager guide](docs/cli.md). For compiling across Linux, macOS, Windows, Android, iOS, C libraries, and freestanding targets, see [cross-compilation and C FFI](docs/cross-compilation.md). Design rationale is recorded in [decisions](docs/decisions.md) and compiler architecture in [roadmap](docs/roadmap.md).

## Building from source

Building Jolt from source requires LLVM 21, a C linker, and an existing `jolt` binary (either `build/jolt` or passed via `JOLT=/path/to/jolt`). On Ubuntu or Debian, install `llvm-21-dev` from `apt.llvm.org` along with `libzstd-dev`:

```bash
sudo apt-get install llvm-21-dev libzstd-dev
make build
make test
```

Run `make bootstrap` to verify Stage 2 and Stage 3 self-compilation match byte for byte. More runnable programs live in [`examples/`](examples/), and editor support for VS Code (syntax highlighting and `jolt lsp`) is in [`editors/vscode`](editors/vscode).

## License

Jolt is licensed under the [MIT License](LICENSE).
