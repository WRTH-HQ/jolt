# Module `std/json`

```ts
import { Json, JsonError, JsonValue } from "std/json";
```

`std/json` supports two complementary ways to work with JSON: compile-time typed parsing and serialization (`Json.parse<T>` and `Json.stringify`) when you know the data shape ahead of time, and dynamic tree parsing (`Json.parseValue` and `JsonValue`) when inspecting arbitrary or loosely typed payloads.

Syntax and schema errors return `JsonError`, which provides `message: string` along with the zero-based byte `offset: number` in the input where parsing stopped.

## Typed JSON with `Json.parse<T>` and `Json.stringify`

`Json.parse<T>(raw: string): Result<T, JsonError>` and `Json.stringify<T>(value: T): string` are generated directly by the compiler from the static memory layout of `T`. Instead of building an intermediate JSON AST, `Json.parse<T>` scans the input directly into the fields of `T`, validating field types and checking required fields as it goes. Optional fields (`T?`) default to `null` when omitted from the input object.

```ts
import { Json, JsonError } from "std/json";

type ServerConfig = {
  host: string;
  port: number;
  tags: string[];
  debug: boolean?;
};

function main(): Result<void, JsonError> {
  const raw = "{\"host\":\"127.0.0.1\",\"port\":8080,\"tags\":[\"api\",\"v1\"]}";
  const cfg = try Json.parse<ServerConfig>(raw);
  console.log(`${cfg.host}:${cfg.port}`);
  console.log(Json.stringify(cfg));
  return Ok();
}
```

## Dynamic JSON with `Json.parseValue` and `JsonValue`

When the schema is unknown or varies per message, call `Json.parseValue(raw: string): Result<JsonValue, JsonError>`. Every `JsonValue` carries a `kind` tag (`"null" | "bool" | "number" | "string" | "array" | "object"`).

Extract primitive values safely with `asBool(): boolean?`, `asNumber(): number?`, and `asString(): string?`, each returning `null` if `kind` does not match. For arrays, use `length(): number` and `at(index: number): JsonValue?`. For objects, use `has(key: string): boolean`, `get(key: string): JsonValue?`, `keys(): string[]`, and `length(): number`. Calling `toJson(): string` serializes any `JsonValue` subtree back into JSON text.

```ts
import { Json, JsonError } from "std/json";

function main(): Result<void, JsonError> {
  const doc = try Json.parseValue("{\"user\":{\"name\":\"Ada\",\"score\":99}}");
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
