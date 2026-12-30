# Files, JSON, and CLI Tools

Practical recipes for reading and writing files, building portable paths, parsing CLI arguments, encoding and decoding JSON, matching text with regular expressions, and compressing data with gzip or deflate.

## Read, write, and stream files

Use `Fs` from `std/fs` for whole-file operations and `Path` from `std/path` to build paths that work across Linux, macOS, and Windows. Use `File` when streaming large files or reading chunk by chunk.

```ts
import { File, Fs } from "std/fs";
import { Path } from "std/path";

function main(): Result<void, Error> {
  const dir = try Fs.createTempDir("jolt-howto-");
  const filePath = Path.join(dir, "notes.txt");

  try Fs.writeText(filePath, "first line\n");
  try Fs.appendText(filePath, "second line\n");

  const info = try Fs.stat(filePath);
  console.log(`${Path.basename(filePath)} (${info.size} bytes)`);

  {
    const handle = try File.open(filePath, "r");
    const head = try handle.read(5);
    console.log(`first chunk: ${head.length} bytes`);
  }

  const all = try Fs.readText(filePath);
  console.log(all.trim());

  try Fs.removeDir(dir);
  return Ok();
}
```

`File` implements `[Symbol.dispose]()`, so closing the block closes the file descriptor automatically. Call `File.close(handle)` to close early and prevent any later use at compile time.

For binary files, use `Fs.readBytes`, `Fs.writeBytes`, and `Fs.appendBytes`. To list or walk directories, use `Fs.readDir(dir)` or recursive `Fs.walk(dir)`.

## Normalize and inspect file paths

Use `Path` from `std/path` for pure lexical path operations without touching the filesystem. On Windows targets it normalizes `\` to `/` automatically.

```ts
import { Path } from "std/path";

function main(): void {
  const joined = Path.join("/var/log", "../etc/jolt.json");
  const clean = Path.normalize(joined);
  console.log(`clean=${clean}`);
  console.log(`dir=${Path.dirname(clean)} base=${Path.basename(clean)} ext=${Path.ext(clean)}`);
  console.log(`absolute=${Path.isAbsolute(clean)}`);
}
```

## Parse CLI flags and style terminal output

Use `Cli` and `Ansi` from `std/cli` together with `Os.args()` from `std/os`. `Cli` parses short flags (`-v`), long flags (`--verbose`, `--no-verbose`), string options (`--host 0.0.0.0` or `--host=0.0.0.0`), integer options (`--port 9090`), positionals after `--`, and generates `--help` output via `cli.helpText()`.

```ts
import { Ansi, Cli } from "std/cli";
import { Os } from "std/os";

function main(): Result<void, Error> {
  const cli = new Cli("serve", "Start a local HTTP server", "0.1.0");
  cli.flag("help", "h", "Show usage");
  cli.flag("verbose", "v", "Print request logs");
  cli.option("host", null, "Bind address", "127.0.0.1");
  cli.intOption("port", "p", "Listen port", "8080");

  const argv = Os.args().length > 0 ? Os.args() : ["-v", "--port=9090", "public"];
  const parsed = try cli.parse(argv);

  if (parsed.flag("help")) {
    console.log(cli.helpText());
    return Ok();
  }

  const host = parsed.optionOr("host", "127.0.0.1");
  const port = parsed.intOptionOr("port", 8080);
  const root = parsed.positionals.at(0) ?? ".";
  const banner = `serving ${root} on ${host}:${port} (verbose=${parsed.flag("verbose")})`;

  console.log(Ansi.enabled() ? Ansi.green(banner) : banner);
  return Ok();
}
```

`Ansi.enabled()` checks whether stdout is a TTY and respects `NO_COLOR`, `FORCE_COLOR`, `CLICOLOR_FORCE`, and `TERM=dumb`.

## Parse and serialize typed JSON

When you know the data shape ahead of time, call `Json.parse<T>` and `Json.stringify` from `std/json`. The compiler generates the parser and serializer directly from the fields of `T` without building an intermediate JSON tree. Optional fields (`T?`) default to `null` when missing.

```ts
import { Json } from "std/json";

type AppConfig = {
  host: string;
  port: u16;
  tags: string[];
  debug: boolean?;
};

function main(): Result<void, Error> {
  const raw = `{"host":"127.0.0.1","port":8080,"tags":["api","v1"]}`;
  const cfg = try Json.parse<AppConfig>(raw);
  console.log(`${cfg.host}:${cfg.port} debug=${cfg.debug ?? false}`);

  const encoded = Json.stringify(cfg);
  console.log(encoded);
  return Ok();
}
```

## Inspect dynamic JSON payloads

When the schema varies at runtime, call `Json.parseValue` to get a `JsonValue` tree, navigate fields with `.get(key)` and `.at(index)`, and extract typed values with `.asString()`, `.asNumber()`, or `.asBool()`.

```ts
import { Json } from "std/json";

function main(): Result<void, Error> {
  const doc = try Json.parseValue(`{"user":{"name":"Ada","roles":["admin","dev"]}}`);
  const user = doc.get("user");
  if (user !== null) {
    const name = user.get("name")?.asString() ?? "guest";
    const firstRole = user.get("roles")?.at(0)?.asString() ?? "none";
    console.log(`${name} (${firstRole})`);
  }
  return Ok();
}
```

## Match, capture, and replace with regular expressions

Use `RegExp.compile` from `std/regex`. Jolt's regex engine uses a linear-time PikeVM, so untrusted inputs cannot trigger catastrophic backtracking.

```ts
import { RegExp } from "std/regex";

function main(): Result<void, Error> {
  const kv = try RegExp.compile("([a-z_]+)=([0-9]+)");
  const hit = kv.match("host=localhost port=8080 workers=4");
  if (hit !== null) {
    console.log(`matched ${hit.text}: key=${hit.groups[0]} value=${hit.groups[1]}`);
  }

  const all = kv.findAll("port=8080 workers=4");
  console.log(all.join(", "));

  const digits = try RegExp.compile("\\d+");
  console.log(digits.replaceAll("v1.20.3", "X"));
  return Ok();
}
```

Compile each pattern once and reuse the `RegExp` object across lines or requests.

## Compress and decompress with gzip, zlib, and deflate

`std/compress` implements gzip, zlib, raw deflate, CRC-32, and Adler-32 in pure Jolt with no external `libz` dependency. Use `Gzip` for `.gz` files and HTTP `Content-Encoding: gzip`, `Zlib` for zlib-framed streams, and `Deflate` for raw RFC 1951 streams.

```ts
import { Checksum, Deflate, Gzip, Zlib } from "std/compress";
import { Utf8 } from "std/io";

function main(): Result<void, Error> {
  const raw = Utf8.encode("jolt compression payload ".repeat(16));

  const gz = Gzip.compress(raw);
  const restoredGz = try Gzip.decompress(gz);
  const text = try Utf8.decode(restoredGz);
  console.log(`gzip: ${raw.length} -> ${gz.length} bytes, ok=${text.byteLength === raw.length}`);

  const z = Zlib.compress(raw);
  const restoredZ = try Zlib.decompress(z);
  console.log(`zlib: ${raw.length} -> ${z.length} bytes, ok=${restoredZ.length === raw.length}`);

  const rawDeflate = Deflate.compress(raw);
  const restoredDeflate = try Deflate.decompress(rawDeflate);
  console.log(`deflate: ${rawDeflate.length} -> ${restoredDeflate.length} bytes`);
  console.log(`crc32=${Checksum.crc32(raw)} adler32=${Checksum.adler32(raw)}`);
  return Ok();
}
```

To write or read a `.gz` file on disk, combine `Gzip.compress` / `Gzip.decompress` with `Fs.writeBytes` and `Fs.readBytes`.

## Next steps

- Filesystem and path APIs: [`std/fs`](../reference/std/fs.md) and [`std/path`](../reference/std/path.md)
- CLI, JSON, regex, and compression APIs: [`std/cli`](../reference/std/cli.md), [`std/json`](../reference/std/json.md), [`std/regex`](../reference/std/regex.md), and [`std/compress`](../reference/std/compress.md)
- Error propagation and `Result` patterns: [Errors and Safety](../explanation/errors-and-safety.md)
