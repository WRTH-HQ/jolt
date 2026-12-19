[← `std/collections`](collections.md) · [`std` Index](README.md) · Next: [`std/fs`](fs.md)

# Module `std/crypto`

```ts
import {
  CryptoError,
  constantTimeEqual,
  constantTimeEqualText,
  fromBase64,
  fromBase64Url,
  fromHex,
  hmacSha256,
  hmacSha256Bytes,
  hmacSha512,
  hmacSha512Bytes,
  randomBytes,
  sha256,
  sha256Bytes,
  sha512,
  sha512Bytes,
  toBase64,
  toBase64Url,
  toHex,
  uuidV4,
} from "std/crypto";
```

`std/crypto` implements SHA-256 and SHA-512 hashing, HMAC-SHA256 and HMAC-SHA512 authentication, constant-time equality, operating-system cryptographic random byte generation, RFC 4122 UUIDv4 generation, and Hex, Base64, and Base64URL codecs in pure Jolt. Decoding routines return `Result<Bytes, CryptoError>`, where `CryptoError` carries a human-readable `message: string`.

## Hashing, HMAC, and constant-time comparison

Use `sha256(text: string): string` (64 hex chars) or `sha512(text: string): string` (128 hex chars) to hash UTF-8 text, and `sha256Bytes` / `sha512Bytes` for raw 32-byte or 64-byte digests.

For keyed message authentication codes, `hmacSha256(key: string, data: string): string` and `hmacSha512(key: string, data: string): string` return lowercase hex digests, with `hmacSha256Bytes` and `hmacSha512Bytes` operating on raw `Bytes`.

When verifying signatures, API tokens, or webhook digests, compare them with `constantTimeEqual(a: Bytes, b: Bytes): boolean` or `constantTimeEqualText(a: string, b: string): boolean` rather than `===` to avoid leaking prefix matches through timing side channels.

## Cryptographic randomness and UUIDs

`randomBytes(count: number): Bytes` fills and returns a `Bytes` buffer of length `count` sourced directly from the host OS CSPRNG: `getrandom` on Linux and Android, `arc4random_buf` on macOS and iOS, and `BCryptGenRandom` on Windows. Always use `randomBytes` rather than [`std/random`](random.md) for session tokens, API keys, salts, or nonces.

`uuidV4(): string` generates a random RFC 4122 version 4 UUID (`xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`) directly from `randomBytes(16)`.

## Hex, Base64, and Base64URL encoding

`toHex(bytes: Bytes): string` formats a byte buffer as lowercase hexadecimal. `fromHex(text: string): Result<Bytes, CryptoError>` decodes hexadecimal input and returns an error if the length is odd or any character is outside `[0-9a-fA-F]`.

`toBase64(bytes: Bytes): string` encodes bytes using standard RFC 4648 Base64 with `=` padding, and `fromBase64` decodes it. For JWTs, OAuth state tokens, and URL-safe payloads, use `toBase64Url(bytes: Bytes): string` (using `-` and `_` without `=` padding) and `fromBase64Url(text: string): Result<Bytes, CryptoError>` (which accepts both padded and unpadded Base64URL).

```ts
import {
  CryptoError,
  constantTimeEqualText,
  fromBase64Url,
  hmacSha256,
  randomBytes,
  sha512,
  toBase64Url,
  uuidV4,
} from "std/crypto";

function verifySignature(secret: string, payload: string, expected: string): boolean {
  return constantTimeEqualText(hmacSha256(secret, payload), expected);
}

function main(): Result<void, CryptoError> {
  const hash = sha512("jolt");
  const sig = hmacSha256("top-secret", "payload");
  const valid = verifySignature("top-secret", "payload", sig);

  const raw = randomBytes(24);
  const encoded = toBase64Url(raw);
  const decoded = try fromBase64Url(encoded);
  const id = uuidV4();

  console.log(`${id} hashLen=${hash.byteLength} valid=${valid} tokenBytes=${decoded.length}`);
  return Ok();
}
```

See [`std/io`](io.md) for converting between `string` and `Bytes`, and [`examples/api_server.jt`](../../examples/api_server.jt) for HMAC-SHA256 request signing in an HTTP service.
