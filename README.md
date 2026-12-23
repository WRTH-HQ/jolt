<p align="center">
  <img src="website/assets/logo.svg" width="84" height="84" alt="Jolt logo" />
</p>

<h1 align="center">Jolt</h1>

<p align="center">
  <strong>TypeScript syntax. Native speed.</strong>
</p>

<p align="center">
  <a href="docs/getting-started.md">Getting Started</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/std/README.md">Standard Library</a> ·
  <a href="examples/">Examples</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

---

Jolt (`v0.8.7`) is a self-hosted compiled systems programming language built for people who know TypeScript. It compiles ahead of time to standalone native machine code through LLVM 21, with no garbage collector, no runtime VM, and compiler-inferred ownership without lifetime annotations.

The compiler, runtime core, standard library, formatter, language server, and package manager are written in Jolt and compile themselves. Prebuilt standalone releases bundle LLVM so you can run and build native binaries out of the box.

## Install

**Linux / macOS:**

```bash
curl -fsSL https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.sh | bash
```

**Windows (PowerShell):**

```powershell
powershell -c "irm https://raw.githubusercontent.com/rink3y/jolt/main/scripts/install.ps1 | iex"
```

Verify the install with `jolt --version`. Linux and Windows releases bundle LLVM, LLD, and minimal CRT libraries with no C compiler required; macOS uses Xcode Command Line Tools (`xcode-select --install`).

## Quick example

Read a file, count word frequencies, sort descending, and print the top ten:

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

Run it directly or compile a stripped native binary:

```bash
jolt run examples/words.jt README.md
jolt build --release examples/words.jt -o words
```

Fallible functions return `Result<T, E>` and propagate with `try` instead of throwing. `slice(0, 10)` returns a zero-copy view, and every heap allocation in `main` frees deterministically on scope exit.

## Highlights

| Area | What ships in Jolt |
| :--- | :--- |
| **Memory safety** | Compiler-inferred ownership and borrowing with zero GC pauses and zero lifetime syntax. Verify any run with `JOLT_CHECK_MEMORY=1`. |
| **Concurrency** | Multi-core `async`/`await` tasks, typed `Channel<T>`, data-race-free `Shared<T>`, `TaskGroup`, and panic `isolate`. |
| **Low-level & FFI** | `@layout("C")`, `Pointer<T>`, `Atomic<T>`, `Arena`, `volatile`, inline assembly, `@extern("C")` FFI, and freestanding builds. |
| **One binary** | `jolt init`, `run`, `build`, `test`, `check`, `watch`, `fmt`, `lsp`, package manager (`jolt.json` + `jolt.lock`), and workspaces. |
| **Cross-targets** | Native executables, static libs, and shared libs for `linux-x64`, `linux-arm64`, `macos-arm64`, `windows-x64`, `android`, and `ios`. |
| **Standard library** | 19 built-in modules (`std/http`, `std/net`, `std/json`, `std/crypto`, `std/compress`, `std/regex`, `std/fs`, `std/test`, and more). |

## Benchmarks at a glance

Portable `jolt build --release` across 21 workloads against C (`gcc -O3`), Rust (Tokio/Hyper), Go 1.26, and Node.js 22 (`17/21` Top-3, `15/21` lowest peak RAM, `0/21` last-place, `22/22` zero leaks):

| Workload | Jolt | C (`gcc -O3`) | Rust | Go 1.26 | Node.js 22 |
| :--- | ---: | ---: | ---: | ---: | ---: |
| **HTTP/1.1** | **31,821 /s** (1.9 MB) | 15,518 /s (2.4 MB) | 8,021 /s (3.8 MB) | 12,710 /s (13.4 MB) | 2,876 /s (54.5 MB) |
| **WebSocket** | **54,427 /s** (1.9 MB) | 43,836 /s (2.7 MB) | 14,239 /s (3.7 MB) | 48,853 /s (10.1 MB) | 8,399 /s (55.4 MB) |
| **1M JSON** | **191.0 MB/s** | 29.0 MB/s | 136.0 MB/s | 36.9 MB/s | 57.4 MB/s |
| **API Service** | **18,609 /s** (7.5 MB) | 14,477 /s (9.2 MB) | 5,226 /s (7.6 MB) | 1,441 /s (50.4 MB) | 2,597 /s (102.1 MB) |
| **Release binary** | **1.05 MB** | 73 KB | 5.31 MB | 10.07 MB | - |

## Documentation

| Section | Links |
| :--- | :--- |
| **Start here** | [Getting Started](docs/getting-started.md) · [Documentation Home](docs/README.md) · [Examples](examples/) |
| **Language guide** | [Basics](docs/basics.md) · [Types](docs/types.md) · [Objects & Generics](docs/objects.md) · [Ownership](docs/ownership.md) · [Errors](docs/errors.md) · [Concurrency](docs/concurrency.md) · [Low-Level](docs/low-level.md) · [Projects](docs/projects.md) |
| **Standard library** | [All 19 `std/*` modules](docs/std/README.md) |
| **Tooling & targets** | [CLI & Package Manager](docs/cli.md) · [Cross-Compilation & C FFI](docs/cross-compilation.md) · [VS Code Extension](editors/vscode) |
| **Architecture** | [Design Decisions](docs/decisions.md) · [Roadmap](docs/roadmap.md) · [Changelog](CHANGELOG.md) |

## Building from source

Building Jolt from source requires LLVM 21, a C linker, and an existing `jolt` binary (`build/jolt` or `JOLT=/path/to/jolt`). On Ubuntu or Debian, install `llvm-21-dev` from `apt.llvm.org` along with `libzstd-dev`:

```bash
sudo apt-get install llvm-21-dev libzstd-dev
make build
make test
```

Run `make bootstrap` to verify Stage 2 and Stage 3 self-compilation match byte for byte. To build the static website and docs locally (Python 3 stdlib only, no Node/npm):

```bash
python3 website/build.py
```

## License

Jolt is licensed under the [MIT License](LICENSE).
