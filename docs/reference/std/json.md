# Module `std/json`

Compile-time typed JSON parsing and serialization (`Json.parse<T>`, `Json.stringify`) alongside dynamic tree inspection (`Json.parseValue`, `JsonValue`). No dependency permission required.

## Import

```ts
import { Json, JsonError, JsonValue } from "std/json";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `JsonError` | Implements `Error`; fields: `message: string`, `offset: number` (zero-based byte offset where parsing failed) |
| `JsonValue` | Dynamic JSON node with tag `kind: "null" \| "bool" \| "number" \| "string" \| "array" \| "object"` |

## Functions & Methods

### `Json`

| Signature | Description |
| --- | --- |
| `Json.parse<T>(raw: string): Result<T, JsonError>` | Compiler-generated zero-AST typed parser validating directly into `T`; omitted `T?` fields default to `null` |
| `Json.stringify<T>(value: T): string` | Compiler-generated typed JSON serializer for `T` |
| `Json.parseValue(raw: string): Result<JsonValue, JsonError>` | Parses arbitrary JSON into a dynamic `JsonValue` tree |

### `JsonValue`

| Signature | Description |
| --- | --- |
| `kind` | `"null" \| "bool" \| "number" \| "string" \| "array" \| "object"` |
| `asBool(): boolean?` | Returns boolean value if `kind === "bool"`, else `null` |
| `asNumber(): number?` | Returns number value if `kind === "number"`, else `null` |
| `asString(): string?` | Returns string value if `kind === "string"`, else `null` |
| `length(): number` | Number of elements (array) or keys (object) |
| `at(index: number): JsonValue?` | Array element at `index`, or `null` |
| `has(key: string): boolean` | Returns `true` if object contains `key` |
| `get(key: string): JsonValue?` | Object field value for `key`, or `null` |
| `keys(): string[]` | Array of object property names |
| `toJson(): string` | Serializes this `JsonValue` subtree back to JSON text |

## Example

```ts
import { Json } from "std/json";

type ServerConfig = {
  host: string;
  port: number;
  tags: string[];
  debug: boolean?;
};

function main(): Result<void, Error> {
  const raw = "{\"host\":\"127.0.0.1\",\"port\":8080,\"tags\":[\"api\",\"v1\"]}";
  const cfg = try Json.parse<ServerConfig>(raw);
  console.log(`${cfg.host}:${cfg.port}`);
  console.log(Json.stringify(cfg));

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
