# Module `std/cli`

Typed command-line flag and option parsing (`Cli`, `ParsedArgs`), automatic `--help` formatting, and ANSI terminal color helpers (`Ansi`). No dependency permission required.

## Import

```ts
import { Ansi, Cli, CliError, FlagSpec, ParsedArgs } from "std/cli";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `CliError` | Implements `Error` (`message: string`); returned by `Cli.parse` on unknown flags or invalid option values |
| `FlagSpec` | Specification record describing a registered flag or option |
| `ParsedArgs` | Parsed command-line arguments returned by `Cli.parse` |

## Functions & Methods

### `Cli`

| Signature | Description |
| --- | --- |
| `new Cli(name: string, description: string = "", version: string = "")` | Creates a parser with program metadata |
| `flag(name: string, short: string? = null, description: string = "")` | Registers a boolean flag (`--verbose`, `-v`, `--no-verbose`, combined `-vc`) |
| `option(name: string, short: string? = null, description: string = "", defaultValue: string? = null)` | Registers a string option (`--host=0.0.0.0`, `--host 0.0.0.0`, `-h 0.0.0.0`) |
| `intOption(name: string, short: string? = null, description: string = "", defaultValue: string? = null)` | Registers an integer option validated during `parse` |
| `parse(argv: string[]): Result<ParsedArgs, CliError>` | Parses an argument list (such as `Os.args()` from [`std/os`](os.md)); arguments after `--` become positionals |
| `helpText(): string` | Formats aligned usage and option help text |

### `ParsedArgs`

| Signature | Description |
| --- | --- |
| `positionals: string[]` | Positional arguments collected during parsing |
| `has(name: string): boolean` | Returns `true` if the flag or option was supplied or defaulted |
| `flag(name: string): boolean` | Returns the boolean state of a flag |
| `option(name: string): string?` | Returns the string option value or `null` |
| `optionOr(name: string, fallback: string): string` | Returns the string option value or `fallback` |
| `intOption(name: string): number?` | Returns the parsed integer option value or `null` |
| `intOptionOr(name: string, fallback: number): number` | Returns the parsed integer option value or `fallback` |
| `values(name: string): string[]` | Returns all values passed for a repeated option |

### `Ansi`

| Signature | Description |
| --- | --- |
| `Ansi.isTty(fd: i32 = 1): boolean` | Checks if file descriptor `fd` is an interactive terminal (enables VT processing on Windows) |
| `Ansi.enabled(fd: i32 = 1): boolean` | Respects `NO_COLOR`, `CLICOLOR_FORCE`, `FORCE_COLOR`, `TERM=dumb`, and `Ansi.isTty(fd)` |
| `Ansi.bold(text)`, `Ansi.dim(text)`, `Ansi.italic(text)`, `Ansi.underline(text)` | Wraps `text` in style escape sequences |
| `Ansi.red`, `Ansi.green`, `Ansi.yellow`, `Ansi.blue`, `Ansi.magenta`, `Ansi.cyan`, `Ansi.white`, `Ansi.gray` | Standard foreground ANSI colors `(text: string) => string` |
| `Ansi.brightRed`, `Ansi.brightGreen`, `Ansi.brightYellow`, `Ansi.brightBlue`, `Ansi.brightCyan` | Bright foreground ANSI colors `(text: string) => string` |
| `Ansi.rgb(r: u8, g: u8, b: u8, text: string): string` | 24-bit truecolor foreground |
| `Ansi.bgRgb(r: u8, g: u8, b: u8, text: string): string` | 24-bit truecolor background |
| `Ansi.strip(text: string): string` | Strips ANSI CSI escape sequences from `text` |

## Example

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
