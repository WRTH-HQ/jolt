# Module `std/cli`

```ts
import { Ansi, Cli, FlagSpec, ParsedArgs } from "std/cli";
```

`std/cli` provides a typed command-line argument parser (`Cli` / `ParsedArgs`) with automatic help text generation and ANSI terminal styling helpers (`Ansi`).

## Defining flags and options

Construct a `new Cli(name, description = "", version = "")`, declare options with `flag`, `option`, and `intOption`, and parse an argument list (such as `Os.args()` from [`std/os`](os.md)) with `parse(argv)`:

- `flag(name, short = null, description = "")` registers a boolean flag (`--verbose`, `-v`, `--no-verbose`, or combined `-vc`).
- `option(name, short = null, description = "", defaultValue = null)` registers a string option (`--host=0.0.0.0`, `--host 0.0.0.0`, or `-h 0.0.0.0`).
- `intOption(name, short = null, description = "", defaultValue = null)` registers an integer option validated during `parse`.
- `helpText(): string` formats an aligned usage and options summary.

`ParsedArgs` exposes `positionals: string[]`, `has(name)`, `flag(name)`, `option(name)`, `optionOr(name, fallback)`, `intOption(name)`, `intOptionOr(name, fallback)`, and `values(name)` for repeated flags. Arguments after `--` are always collected as positionals.

## Terminal colors (`Ansi`)

`Ansi` provides TTY detection, color styling, and escape-sequence stripping:

- Terminal detection: `Ansi.isTty(fd: i32 = 1): boolean` checks whether `fd` is an interactive terminal (enabling virtual terminal processing on Windows), and `Ansi.enabled(fd: i32 = 1): boolean` respects `NO_COLOR`, `CLICOLOR_FORCE`, `FORCE_COLOR`, `TERM=dumb`, and `Ansi.isTty(fd)`.
- Styles: `Ansi.bold`, `Ansi.dim`, `Ansi.italic`, `Ansi.underline`.
- Standard colors: `Ansi.red`, `Ansi.green`, `Ansi.yellow`, `Ansi.blue`, `Ansi.magenta`, `Ansi.cyan`, `Ansi.white`, `Ansi.gray`.
- Bright colors: `Ansi.brightRed`, `Ansi.brightGreen`, `Ansi.brightYellow`, `Ansi.brightBlue`, `Ansi.brightCyan`.
- 24-bit truecolor: `Ansi.rgb(r: u8, g: u8, b: u8, text: string): string` (foreground) and `Ansi.bgRgb(r: u8, g: u8, b: u8, text: string): string` (background).
- Cleanup: `Ansi.strip(text: string): string` removes ANSI CSI escape sequences.

```ts
import { Ansi, Cli } from "std/cli";

function main(): Result<void, Error> {
  const cli = new Cli("mytool", "Example CLI", "0.1.0");
  cli.flag("verbose", "v", "Verbose output");
  cli.intOption("port", "p", "Listen port", "8080");

  const parsed = try cli.parse(["-v", "--port=9090", "serve"]);
  const msg = `port=${parsed.intOptionOr("port", 8080)}`;
  console.log(Ansi.enabled() ? Ansi.green(msg) : msg);
  console.log(parsed.positionals.join(", "));
  return Ok();
}
```
