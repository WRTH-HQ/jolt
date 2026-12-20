[`std` Index](README.md) · Next: [`std/collections`](collections.md)

# Module `std/cli`

```ts
import { Ansi, Cli, CliError, FlagSpec, ParsedArgs } from "std/cli";
```

`std/cli` provides a typed command-line argument parser (`Cli` / `ParsedArgs`) with automatic help text generation and ANSI terminal styling helpers (`Ansi`).

## Defining flags and options

Construct a `new Cli(name, description = "", version = "")`, declare options with `flag`, `option`, and `intOption`, and parse an argument list (such as `args()` from [`std/os`](os.md)) with `parse(argv)`:

- `flag(name, short = null, description = "")` registers a boolean flag (`--verbose`, `-v`, `--no-verbose`, or combined `-vc`).
- `option(name, short = null, description = "", defaultValue = null)` registers a string option (`--host=0.0.0.0`, `--host 0.0.0.0`, or `-h 0.0.0.0`).
- `intOption(name, short = null, description = "", defaultValue = null)` registers an integer option validated during `parse`.
- `helpText(): string` formats an aligned usage and options summary.

`ParsedArgs` exposes `positionals: string[]`, `has(name)`, `flag(name)`, `option(name)`, `optionOr(name, fallback)`, `intOption(name)`, `intOptionOr(name, fallback)`, and `values(name)` for repeated flags. Arguments after `--` are always collected as positionals.

## Terminal colors (`Ansi`)

`Ansi` exposes `bold`, `dim`, `red`, `green`, `yellow`, `blue`, `cyan`, `gray`, and `strip` (which removes ANSI CSI escape sequences).

```ts
import { Ansi, Cli, CliError } from "std/cli";

function main(): Result<void, CliError> {
  const cli = new Cli("mytool", "Example CLI", "0.1.0");
  cli.flag("verbose", "v", "Verbose output");
  cli.intOption("port", "p", "Listen port", "8080");

  const parsed = try cli.parse(["-v", "--port=9090", "serve"]);
  console.log(Ansi.green(`port=${parsed.intOptionOr("port", 8080)}`));
  console.log(parsed.positionals.join(", "));
  return Ok();
}
```
