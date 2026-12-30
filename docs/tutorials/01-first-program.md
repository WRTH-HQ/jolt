# 1. Your First Program

In this lesson, you will install Jolt, run a single-file program, compile it into a standalone native binary, and create your first multi-file Jolt project. You do not need any prior experience with systems programming or compiled languages.

## Step 1: Install Jolt

Jolt distributes self-contained toolchains for Linux (`x86_64` and `aarch64`), macOS (`aarch64`), and Windows (`x86_64`). Each release archive includes the `jolt` compiler, its bundled LLVM 21 library, the core runtime (`libjolt_core`), and the standard library (`lib/std/`).

### Linux and macOS

Run the installer script in your terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.sh | bash
```

On macOS, Jolt uses Apple's linker from Xcode Command Line Tools. If you have not installed them yet, run `xcode-select --install`.

### Windows

Run the installer in PowerShell:

```powershell
powershell -c "irm https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.ps1 | iex"
```

On Linux and Windows, standalone releases bundle the LLD linker and minimal C runtime libraries, so you do not need to install GCC, Clang, or MSVC separately.

### From source

If you prefer to build Jolt from its Git repository, you need LLVM 21 (`llvm-21-dev`, `libzstd-dev`), a C linker, and an existing `jolt` binary (`build/jolt` or `JOLT=/path/to/jolt`):

```bash
git clone https://github.com/WRTH-HQ/jolt.git
cd jolt
make build
make test
```

### Verify the installation

The installer unpacks Jolt into `~/.jolt` and adds `~/.jolt/bin` to your shell profile. Open a new terminal and check that `jolt` is on your `PATH`:

```bash
jolt --version
```

You should see the installed Jolt version printed to the terminal.

## Step 2: Write and run `hello.jt`

Create a new file named `hello.jt` in a working directory of your choice and add the following code:

```ts
function main(): void {
  console.log("Hello, Jolt!");
}
```

If you have written JavaScript or TypeScript before, notice one immediate difference: `console.log` is inside a `main` function, not sitting at the top level of the file. A Jolt file holds declarations only at the top level (functions, types, classes, imports, exports, and compile-time constants). When your program starts, the operating system enters `main`.

Now run the file:

```bash
jolt run hello.jt
```

You should see:

```text
Hello, Jolt!
```

Behind the scenes, `jolt run` did more than interpret your text file. It checked your types and memory usage rules, translated your code into machine instructions for your CPU using LLVM, linked it into a temporary executable, and ran that executable.

## Step 3: Compile a native binary

When you run a Python or Node.js script, the target machine must have Python or Node.js installed to read and execute your code. A compiled systems language works differently: the compiler translates your source code ahead of time into a **native binary**, a file containing raw machine instructions that your CPU executes directly.

Build a native binary from `hello.jt`:

```bash
jolt build hello.jt -o hello
./hello
```

On Windows, run `.\hello.exe` (or `jolt build hello.jt -o hello.exe`).

The output is the same:

```text
Hello, Jolt!
```

The file `hello` is a standalone program. You can copy it to another machine with the same operating system and CPU architecture and run it without installing Jolt there.

### Debug builds vs release builds

By default, `jolt build` creates a **debug build**. Debug builds compile quickly, keep debug symbols for stack traces, and enable extra safety checks such as integer overflow traps.

When you are ready to ship a program or measure its speed, add `--release`:

```bash
jolt build --release hello.jt -o hello
./hello
```

A release build turns on LLVM `-O3` optimizations, link-time optimization (LTO), dead-code stripping, and cross-module inlining with `libjolt_core.bc`. It takes a little longer to compile, and produces a smaller, faster binary.

## Step 4: Create a Jolt project

Single `.jt` files are great for quick experiments, and real programs usually grow to multiple files, tests, and dependencies. The `jolt init` command sets up a standard project layout in the current directory.

Create a folder named `greeter`, enter it, and initialize the project:

```bash
mkdir greeter
cd greeter
jolt init
```

Jolt prints `initialized Jolt package \`greeter\`` and creates two files:

```text
greeter/
  jolt.json
  src/
    main.jt
```

Open `jolt.json`:

```json
{
  "name": "greeter",
  "version": "0.1.0",
  "entry": "src/main.jt",
  "dependencies": {}
}
```

This manifest describes your package:

- `name` and `version` identify the package.
- `entry` tells `jolt run`, `jolt build`, and `jolt check` which file contains `main`.
- `dependencies` lists external packages when your project uses them.

Now open `src/main.jt`:

```ts
function main() {
  console.log("hello from greeter");
}
```

Inside a project folder, you do not have to type `src/main.jt` every time. Run the project directly:

```bash
jolt run
```

```text
hello from greeter
```

## Step 5: Read command-line input and use the everyday tools

Let's make `greeter` greet a name passed on the command line. Jolt's standard library provides `Os` in `std/os`, and `Os.args()` returns the arguments passed to your program as an array of strings.

Replace `src/main.jt` with this code:

```ts
import { Os } from "std/os";

function main(): void {
  const args = Os.args();
  const name = args.at(0) ?? "world";
  console.log(`Hello, ${name}!`);
}
```

A few details to notice here:

- `import { Os } from "std/os";` pulls in the OS module from the built-in standard library.
- `args.at(0)` safely looks up the first argument. If no argument was passed, it returns `null` instead of crashing.
- `?? "world"` supplies `"world"` whenever the left side is `null`.

Before running it, try two commands you will use constantly while writing Jolt:

```bash
jolt fmt
jolt check
```

- `jolt fmt` formats every `.jt` file in your project into Jolt's single standard style.
- `jolt check` checks syntax, types, ownership, and permissions without linking a binary, which makes it fast for verifying changes as you edit.

Now build the project and pass a name to the binary:

```bash
jolt build -o greeter
./greeter
./greeter Ada
```

You should see:

```text
Hello, world!
Hello, Ada!
```

You can also pass arguments directly with `jolt run` when specifying the file:

```bash
jolt run src/main.jt Ada
```

```text
Hello, Ada!
```

## What you learned

You installed Jolt, compiled and ran a standalone native binary, created a project with `jolt init`, inspected `jolt.json`, read command-line arguments from `std/os`, and used `jolt fmt`, `jolt check`, `jolt run`, and `jolt build`.

## Next steps

- Continue to [2. Data & Control Flow](02-data-and-control-flow.md) to work with variables, integer widths, UTF-8 strings, arrays, functions, and loops.
- For all CLI subcommands and `jolt.json` fields, see [CLI and Manifest Reference](../reference/cli-and-manifest.md).
- If you already know TypeScript and want a quick map of what is different in Jolt, read [Coming from TypeScript](../explanation/coming-from-typescript.md).
