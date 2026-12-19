[← `std/collections`](collections.md) · [`std` Index](README.md) · [`std/fs` →](fs.md)

# Module `std/crypto`

```ts
import {
  sha256,
  sha256Bytes,
  hmacSha256,
  hmacSha256Bytes,
  randomBytes,
  toHex,
  fromHex,
  toBase64,
  fromBase64,
  CryptoError,
} from "std/crypto";
```

Cryptographic hashing (SHA-256, HMAC-SHA256), OS-backed cryptographically secure random bytes, and Hex/Base64 encoding and decoding.

---

## Error Type

### Class `CryptoError`

| Field | Type | Description |
| --- | --- | --- |
| `message` | `string` | Human-readable decoding or validation failure reason. |

---

## Hashing & Message Authentication

| Signature | Description |
| --- | --- |
| `sha256(text: string): string` | Computes the SHA-256 digest of UTF-8 `text` as a 64-character lowercase hex string. |
| `sha256Bytes(bytes: Bytes): Bytes` | Computes the raw 32-byte SHA-256 digest of `bytes`. |
| `hmacSha256(key: string, data: string): string` | Computes HMAC-SHA256 over UTF-8 `key` and `data`, returning a 64-character lowercase hex string. |
| `hmacSha256Bytes(key: Bytes, data: Bytes): Bytes` | Computes the raw 32-byte HMAC-SHA256 digest over raw byte slices. |

---

## Cryptographic Randomness

| Signature | Description |
| --- | --- |
| `randomBytes(count: number): Bytes` | Returns `count` cryptographically secure random bytes from the OS CSPRNG (`getrandom` on Linux/Android, `arc4random_buf` on macOS/iOS, `BCryptGenRandom` on Windows). |

---

## Encoding & Decoding

| Signature | Description |
| --- | --- |
| `toHex(bytes: Bytes): string` | Encodes `bytes` into lowercase hexadecimal (`[0-9a-f]`). |
| `fromHex(text: string): Result<Bytes, CryptoError>` | Decodes hexadecimal `text` into bytes. Returns `Err(CryptoError)` on odd length or invalid hex digits. |
| `toBase64(bytes: Bytes): string` | Encodes `bytes` using standard RFC 4648 Base64 with `=` padding. |
| `fromBase64(text: string): Result<Bytes, CryptoError>` | Decodes Base64 `text` (ignoring ASCII whitespace). Returns `Err(CryptoError)` on malformed input or invalid padding. |

---

## Example

```ts
import {
  sha256,
  hmacSha256,
  randomBytes,
  toBase64,
  fromBase64,
  CryptoError,
} from "std/crypto";

function verifySignature(secret: string, payload: string, expected: string): boolean {
  return hmacSha256(secret, payload) === expected;
}

function main(): Result<void, CryptoError> {
  const hash = sha256("jolt");
  const sig = hmacSha256("top-secret", "payload");
  const valid = verifySignature("top-secret", "payload", sig);

  const raw = randomBytes(24);
  const encoded = toBase64(raw);
  const decoded = try fromBase64(encoded);

  console.log(`${hash} valid=${valid} tokenBytes=${decoded.length}`);
  return Ok();
}
```

---

## See Also

- [`std/io`](io.md) — `TextEncoder` / `TextDecoder` for `string` ↔ `Bytes`
- [`std/random`](random.md) — non-cryptographic floating-point PRNG
- [`examples/api_server.jt`](../../examples/api_server.jt)
