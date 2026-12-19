[← `std/io`](io.md) · [`std` Index](README.md) · Next: [`std/math`](math.md)

# Module `std/json`

```ts
import { parse, stringify, parseValue, JsonValue, JsonError } from "std/json";
```

`std/json` supports two complementary ways to work with JSON: compile-time typed parsing and serialization (`parse<T>` and `stringify`) when you know the data shape ahead of time, and dynamic tree parsing (`parseValue` and `JsonValue`) when inspecting arbitrary or loosely typed payloads.

Syntax and schema errors return `JsonError`, which provides `message: string` along with the zero-based byte `offset: number` in the input where parsing stopped.

## Typed JSON with `parse<T>` and `stringify`

`parse<T>(raw: string): Result<T, JsonError>` and `stringify<T>(value: T): string` are generated directly by the compiler from the static memory layout of `T`. Instead of building an intermediate JSON AST, `parse<T>` scans the input directly into the fields of `T`, validating field types and checking required fields as it goes. Optional fields (`T?`) default to `null` when omitted from the input object.

```ts
import { parse, stringify, JsonError } from "std/json";

type ServerConfig = {
  host: string;
  port: number;
  tags: string[];
  debug: boolean?;
};

function main(): Result<void, JsonError> {
  const raw = "{\"host\":\"127.0.0.1\",\"port\":8080,\"tags\":[\"api\",\"v1\"]}";
  const cfg = try parse<ServerConfig>(raw);
  console.log(`${cfg.host}:${cfg.port}`);
  console.log(stringify(cfg));
  return Ok();
}
```

## Dynamic JSON with `parseValue` and `JsonValue`

When the schema is unknown or varies per message, call `parseValue(raw: string): Result<JsonValue, JsonError>`. Every `JsonValue` carries a `kind` tag (`"null" | "bool" | "number" | "string" | "array" | "object"`).

Extract primitive values safely with `asBool(): boolean?`, `asNumber(): number?`, and `asString(): string?`, each returning `null` if `kind` does not match. For arrays, use `length(): number` and `at(index: number): JsonValue?`. For objects, use `has(key: string): boolean`, `get(key: string): JsonValue?`, `keys(): string[]`, and `length(): number`. Calling `toJson(): string` serializes any `JsonValue` subtree back into JSON text.

```ts
import { parseValue, JsonError } from "std/json";

function main(): Result<void, JsonError> {
  const doc = try parseValue("{\"user\":{\"name\":\"Ada\",\"score\":99}}");
  const user = doc.get("user");
  if (user !== null) {
    const name = user.get("name")?.asString() ?? "unknown";
    const score = user.get("score")?.asNumber() ?? 0;
    console.log(`${name}: ${score}`);
  }
  return Ok();
}
```

See [`std/http`](http.md) for JSON HTTP responses and [`examples/json_config.jt`](../../examples/json_config.jt) for a complete runnable example.
