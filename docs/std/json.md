[← `std/io`](io.md) · [`std` Index](README.md) · [`std/math` →](math.md)

# Module `std/json`

```ts
import { parse, stringify, parseValue, JsonValue, JsonError } from "std/json";
```

Zero-reflection, compile-time typed JSON serialization and deserialization (`parse<T>` and `stringify`), alongside dynamic tree parsing (`parseValue` / `JsonValue`) for untyped payloads.

---

## Error Type

### Class `JsonError`

| Field | Type | Description |
| --- | --- | --- |
| `message` | `string` | Description of the syntax or schema mismatch. |
| `offset` | `number` | Zero-based byte offset in the input string where parsing failed. |

---

## Typed Serialization & Deserialization

`parse<T>` and `stringify` are specialized by the compiler directly for `T`'s memory layout — no runtime reflection or intermediate AST is allocated.

| Signature | Description |
| --- | --- |
| `parse<T>(raw: string): Result<T, JsonError>` | Parses JSON string `raw` directly into a typed Jolt value `T` (primitives, arrays, objects, optionals, nested structs). |
| `stringify<T>(value: T): string` | Serializes `value` into a compact JSON string. |

### Example (Typed)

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

---

## Dynamic JSON (`parseValue` & `JsonValue`)

Use `parseValue` when the JSON schema is not known at compile time.

| Signature | Description |
| --- | --- |
| `parseValue(raw: string): Result<JsonValue, JsonError>` | Parses any valid JSON document into a dynamic `JsonValue` tree. |

### Class `JsonValue`

| Member | Type | Description |
| --- | --- | --- |
| `kind` | `"null" \| "bool" \| "number" \| "string" \| "array" \| "object"` | Active JSON value kind. |
| `asBool(): boolean?` | Method | Returns the boolean value if `kind === "bool"`, else `null`. |
| `asNumber(): number?` | Method | Returns the numeric value if `kind === "number"`, else `null`. |
| `asString(): string?` | Method | Returns the string value if `kind === "string"`, else `null`. |
| `length(): number` | Method | Element count for arrays, key count for objects, `0` otherwise. |
| `at(index: number): JsonValue?` | Method | Borrows the element at `index` for arrays, or `null`. |
| `has(key: string): boolean` | Method | Returns `true` if an object contains `key`. |
| `get(key: string): JsonValue?` | Method | Borrows the field value for `key` on objects, or `null`. |
| `keys(): string[]` | Method | Returns all keys of an object in insertion order. |
| `toJson(): string` | Method | Re-serializes the dynamic tree back to JSON text. |

### Example (Dynamic)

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

---

## See Also

- [`std/http`](http.md) — `Response.json` and HTTP APIs
- [`examples/json_config.jt`](../../examples/json_config.jt)
