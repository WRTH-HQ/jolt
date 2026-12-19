[← `std/collections`](collections.md) · [`std` Index](README.md) · Next: [`std/fs`](fs.md)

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

`std/crypto` implements SHA-256 hashing, HMAC-SHA256 authentication, operating-system cryptographic random byte generation, and Hex and Base64 codecs in pure Jolt. Decoding routines return `Result<Bytes, CryptoError>`, where `CryptoError` carries a human-readable `message: string`.

## Hashing and HMAC

Use `sha256(text: string): string` to hash UTF-8 text and receive a 64-character lowercase hexadecimal digest, or `sha256Bytes(bytes: Bytes): Bytes` when working directly with binary buffers and wanting the raw 32-byte digest.

For keyed message authentication codes, `hmacSha256(key: string, data: string): string` returns a 64-character lowercase hex digest and `hmacSha256Bytes(key: Bytes, data: Bytes): Bytes` operates on raw bytes.

## Cryptographic randomness

`randomBytes(count: number): Bytes` fills and returns a `Bytes` buffer of length `count` sourced directly from the host OS CSPRNG: `getrandom` on Linux and Android, `arc4random_buf` on macOS and iOS, and `BCryptGenRandom` on Windows. Always use `randomBytes` rather than [`std/random`](random.md) for session tokens, API keys, salts, or nonces.

## Hex and Base64 encoding

`toHex(bytes: Bytes): string` formats a byte buffer as lowercase hexadecimal. `fromHex(text: string): Result<Bytes, CryptoError>` decodes hexadecimal input and returns an error if the length is odd or any character is outside `[0-9a-fA-F]`.

`toBase64(bytes: Bytes): string` encodes bytes using standard RFC 4648 Base64 with `=` padding. `fromBase64(text: string): Result<Bytes, CryptoError>` skips ASCII whitespace while decoding and returns `Err(CryptoError)` if the input length is not a multiple of 4, contains invalid characters, or has misplaced padding.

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

See [`std/io`](io.md) for converting between `string` and `Bytes`, and [`examples/api_server.jt`](../../examples/api_server.jt) for HMAC-SHA256 request signing in an HTTP service.
