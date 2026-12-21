[← `std/compress`](compress.md) · [`std` Index](README.md) · Next: [`std/fs`](fs.md)

# Module `std/crypto`

```ts
import {
  AesGcm,
  Base64,
  CryptoError,
  Ed25519,
  Ed25519KeyPair,
  Hex,
  Hkdf,
  Pbkdf2,
  Sha256,
  Sha512,
  X25519,
  X25519KeyPair,
  randomBytes,
  secureEqual,
  secureEqualText,
  uuid,
} from "std/crypto";
```

`std/crypto` provides SHA-256 and SHA-512 hashing, HMAC-SHA256 and HMAC-SHA512 authentication, PBKDF2 and HKDF key derivation, AES-256-GCM authenticated encryption, Ed25519 digital signatures, X25519 key agreement, constant-time equality, operating-system cryptographic random byte generation, RFC 4122 UUIDv4 generation, and Hex, Base64, and Base64URL codecs. SHA-256, SHA-512, and PBKDF2 automatically accelerate through the system `libcrypto` when present and fall back transparently to pure-Jolt implementations. Fallible routines return `Result<T, CryptoError>`, where `CryptoError` carries a human-readable `message: string`.

## Hashing, HMAC, and constant-time comparison

Use `Sha256.hash(text: string): string` (64 hex chars) or `Sha512.hash(text: string): string` (128 hex chars) to hash UTF-8 text, and `Sha256.bytes(data: Bytes): Bytes` / `Sha512.bytes(data: Bytes): Bytes` for raw 32-byte or 64-byte digests.

For keyed message authentication codes, `Sha256.hmac(key: string, data: string): string` and `Sha512.hmac(key: string, data: string): string` return lowercase hex digests, with `Sha256.hmacBytes(key: Bytes, data: Bytes): Bytes` and `Sha512.hmacBytes(key: Bytes, data: Bytes): Bytes` operating on raw `Bytes`.

When verifying signatures, API tokens, or webhook digests, compare them with `secureEqual(a: Bytes, b: Bytes): boolean` or `secureEqualText(a: string, b: string): boolean` rather than `===` to avoid leaking prefix matches through timing side channels.

## Key derivation (`Pbkdf2` and `Hkdf`)

Derive password keys with `Pbkdf2.sha256(password: Bytes, salt: Bytes, iterations: number, length: number): Result<Bytes, CryptoError>` or `Pbkdf2.sha512(password, salt, iterations, length)`. Use a random 16-byte salt from `randomBytes` and a high iteration count (such as `600000` for PBKDF2-HMAC-SHA256) when hashing passwords.

Expand high-entropy secrets (such as an X25519 shared secret) into subkeys with RFC 5869 HKDF: `Hkdf.sha256(ikm: Bytes, salt: Bytes, info: Bytes, length: number): Result<Bytes, CryptoError>` and `Hkdf.sha512(ikm, salt, info, length)`. The separate `extractSha256`/`expandSha256` and `extractSha512`/`expandSha512` steps are also exposed when deriving multiple keys from one PRK.

## Authenticated encryption (`AesGcm`)

Encrypt payloads with `AesGcm.encrypt(key: Bytes, nonce: Bytes, plaintext: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>`, using a 32-byte key and a unique 12-byte nonce per message. The returned `Bytes` buffer appends the 16-byte GCM authentication tag to the ciphertext.

Decrypt and verify with `AesGcm.decrypt(key: Bytes, nonce: Bytes, ciphertextAndTag: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>`. Any modification to the ciphertext, authentication tag, or associated data (`aad`) returns `Err` instead of unauthenticated plaintext.

## Digital signatures (`Ed25519`) and key exchange (`X25519`)

Generate a fresh 32-byte raw key pair with `Ed25519.generate(): Result<Ed25519KeyPair, CryptoError>` (`{ publicKey: Bytes, privateKey: Bytes }`), or derive the 32-byte public key from an existing 32-byte private seed with `Ed25519.publicKey(privateKey: Bytes)`. Sign arbitrary byte payloads with `Ed25519.sign(privateKey: Bytes, message: Bytes): Result<Bytes, CryptoError>` (producing a 64-byte RFC 8032 signature) and verify them with `Ed25519.verify(publicKey: Bytes, message: Bytes, signature: Bytes): Result<boolean, CryptoError>`.

For Diffie-Hellman key agreement over Curve25519, generate a key pair with `X25519.generate(): Result<X25519KeyPair, CryptoError>`, derive a public key with `X25519.publicKey(privateKey: Bytes)`, and compute a 32-byte shared secret with `X25519.sharedSecret(privateKey: Bytes, peerPublicKey: Bytes): Result<Bytes, CryptoError>`. Pass the shared secret through `Hkdf.sha256` before using it as an `AesGcm` key.

## Cryptographic randomness and UUIDs

`randomBytes(count: number): Bytes` fills and returns a `Bytes` buffer of length `count` sourced directly from the host OS CSPRNG: `getrandom` on Linux and Android, `arc4random_buf` on macOS and iOS, and `BCryptGenRandom` on Windows. Always use `randomBytes` rather than [`std/random`](random.md) for session tokens, API keys, salts, or nonces.

`uuid(): string` generates a random RFC 4122 version 4 UUID (`xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`) sourced from the OS CSPRNG.

## Hex, Base64, and Base64URL encoding

`Hex.encode(bytes: Bytes): string` formats a byte buffer as lowercase hexadecimal. `Hex.decode(text: string): Result<Bytes, CryptoError>` decodes hexadecimal input and returns an error if the length is odd or any character is outside `[0-9a-fA-F]`.

`Base64.encode(bytes: Bytes): string` encodes bytes using standard RFC 4648 Base64 with `=` padding, and `Base64.decode(text: string): Result<Bytes, CryptoError>` decodes it. For JWTs, OAuth state tokens, and URL-safe payloads, use `Base64.encodeUrl(bytes: Bytes): string` (using `-` and `_` without `=` padding) and `Base64.decodeUrl(text: string): Result<Bytes, CryptoError>` (which accepts both padded and unpadded Base64URL).

```ts
import {
  AesGcm,
  Base64,
  CryptoError,
  Ed25519,
  Sha256,
  Sha512,
  randomBytes,
  secureEqualText,
  uuid,
} from "std/crypto";
import { Utf8 } from "std/io";

function verifySignature(secret: string, payload: string, expected: string): boolean {
  return secureEqualText(Sha256.hmac(secret, payload), expected);
}

function main(): Result<void, CryptoError> {
  const hash = Sha512.hash("jolt");
  const sig = Sha256.hmac("top-secret", "payload");
  const valid = verifySignature("top-secret", "payload", sig);

  const key = randomBytes(32);
  const nonce = randomBytes(12);
  const sealed = try AesGcm.encrypt(key, nonce, Utf8.encode("secret"), null);
  const opened = try AesGcm.decrypt(key, nonce, sealed, null);

  const kp = try Ed25519.generate();
  const edSig = try Ed25519.sign(kp.privateKey, opened);
  const edOk = try Ed25519.verify(kp.publicKey, opened, edSig);

  const encoded = Base64.encodeUrl(randomBytes(24));
  const decoded = try Base64.decodeUrl(encoded);
  const id = uuid();

  console.log(`${id} hashLen=${hash.byteLength} valid=${valid} edOk=${edOk} tokenBytes=${decoded.length}`);
  return Ok();
}
```

See [`std/io`](io.md) for converting between `string` and `Bytes`, and [`examples/api_server.jt`](../../examples/api_server.jt) for HMAC-SHA256 request signing in an HTTP service.
