[← `std/compress`](compress.md) · [`std` Index](README.md) · Next: [`std/fs`](fs.md)

# Module `std/crypto`

```ts
import {
  CryptoError,
  Ed25519KeyPair,
  aes256GcmDecrypt,
  aes256GcmEncrypt,
  ed25519KeyPair,
  ed25519PublicKey,
  ed25519Sign,
  ed25519Verify,
  fromBase64,
  fromBase64Url,
  fromHex,
  hmacSha256,
  hmacSha256Bytes,
  hmacSha512,
  hmacSha512Bytes,
  randomBytes,
  secureEqual,
  secureEqualText,
  sha256,
  sha256Bytes,
  sha512,
  sha512Bytes,
  toBase64,
  toBase64Url,
  toHex,
  uuid,
} from "std/crypto";
```

`std/crypto` provides SHA-256 and SHA-512 hashing, HMAC-SHA256 and HMAC-SHA512 authentication, AES-256-GCM authenticated encryption, Ed25519 digital signatures, constant-time equality, operating-system cryptographic random byte generation, RFC 4122 UUIDv4 generation, and Hex, Base64, and Base64URL codecs. SHA-256 and SHA-512 automatically accelerate through the system `libcrypto` when present and fall back transparently to pure-Jolt implementations. Fallible routines return `Result<T, CryptoError>`, where `CryptoError` carries a human-readable `message: string`.

## Hashing, HMAC, and constant-time comparison

Use `sha256(text: string): string` (64 hex chars) or `sha512(text: string): string` (128 hex chars) to hash UTF-8 text, and `sha256Bytes` / `sha512Bytes` for raw 32-byte or 64-byte digests.

For keyed message authentication codes, `hmacSha256(key: string, data: string): string` and `hmacSha512(key: string, data: string): string` return lowercase hex digests, with `hmacSha256Bytes` and `hmacSha512Bytes` operating on raw `Bytes`.

When verifying signatures, API tokens, or webhook digests, compare them with `secureEqual(a: Bytes, b: Bytes): boolean` or `secureEqualText(a: string, b: string): boolean` rather than `===` to avoid leaking prefix matches through timing side channels.

## Authenticated encryption (`AES-256-GCM`)

Encrypt payloads with `aes256GcmEncrypt(key: Bytes, nonce: Bytes, plaintext: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>`, using a 32-byte key and a unique 12-byte nonce per message. The returned `Bytes` buffer appends the 16-byte GCM authentication tag to the ciphertext.

Decrypt and verify with `aes256GcmDecrypt(key: Bytes, nonce: Bytes, ciphertextAndTag: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>`. Any modification to the ciphertext, authentication tag, or associated data (`aad`) returns `Err` instead of unauthenticated plaintext.

## Digital signatures (`Ed25519`)

Generate a fresh 32-byte raw key pair with `ed25519KeyPair(): Result<Ed25519KeyPair, CryptoError>` (`{ publicKey: Bytes, privateKey: Bytes }`), or derive the 32-byte public key from an existing 32-byte private seed with `ed25519PublicKey(privateKey: Bytes)`. Sign arbitrary byte payloads with `ed25519Sign(privateKey: Bytes, message: Bytes): Result<Bytes, CryptoError>` (producing a 64-byte RFC 8032 signature) and verify them with `ed25519Verify(publicKey: Bytes, message: Bytes, signature: Bytes): Result<boolean, CryptoError>`.

## Cryptographic randomness and UUIDs

`randomBytes(count: number): Bytes` fills and returns a `Bytes` buffer of length `count` sourced directly from the host OS CSPRNG: `getrandom` on Linux and Android, `arc4random_buf` on macOS and iOS, and `BCryptGenRandom` on Windows. Always use `randomBytes` rather than [`std/random`](random.md) for session tokens, API keys, salts, or nonces.

`uuid(): string` generates a random RFC 4122 version 4 UUID (`xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`) sourced from the OS CSPRNG.

## Hex, Base64, and Base64URL encoding

`toHex(bytes: Bytes): string` formats a byte buffer as lowercase hexadecimal. `fromHex(text: string): Result<Bytes, CryptoError>` decodes hexadecimal input and returns an error if the length is odd or any character is outside `[0-9a-fA-F]`.

`toBase64(bytes: Bytes): string` encodes bytes using standard RFC 4648 Base64 with `=` padding, and `fromBase64` decodes it. For JWTs, OAuth state tokens, and URL-safe payloads, use `toBase64Url(bytes: Bytes): string` (using `-` and `_` without `=` padding) and `fromBase64Url(text: string): Result<Bytes, CryptoError>` (which accepts both padded and unpadded Base64URL).

```ts
import {
  CryptoError,
  aes256GcmDecrypt,
  aes256GcmEncrypt,
  ed25519KeyPair,
  ed25519Sign,
  ed25519Verify,
  fromBase64Url,
  hmacSha256,
  randomBytes,
  secureEqualText,
  sha512,
  toBase64Url,
  uuid,
} from "std/crypto";
import { TextEncoder } from "std/io";

function verifySignature(secret: string, payload: string, expected: string): boolean {
  return secureEqualText(hmacSha256(secret, payload), expected);
}

function main(): Result<void, CryptoError> {
  const hash = sha512("jolt");
  const sig = hmacSha256("top-secret", "payload");
  const valid = verifySignature("top-secret", "payload", sig);

  const key = randomBytes(32);
  const nonce = randomBytes(12);
  const sealed = try aes256GcmEncrypt(key, nonce, TextEncoder.encode("secret"), null);
  const opened = try aes256GcmDecrypt(key, nonce, sealed, null);

  const kp = try ed25519KeyPair();
  const edSig = try ed25519Sign(kp.privateKey, opened);
  const edOk = try ed25519Verify(kp.publicKey, opened, edSig);

  const encoded = toBase64Url(randomBytes(24));
  const decoded = try fromBase64Url(encoded);
  const id = uuid();

  console.log(`${id} hashLen=${hash.byteLength} valid=${valid} edOk=${edOk} tokenBytes=${decoded.length}`);
  return Ok();
}
```

See [`std/io`](io.md) for converting between `string` and `Bytes`, and [`examples/api_server.jt`](../../examples/api_server.jt) for HMAC-SHA256 request signing in an HTTP service.
