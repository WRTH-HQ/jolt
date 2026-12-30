# Module `std/crypto`

Cryptographic hashing (`Sha256`, `Sha512`), HMAC, key derivation (`Pbkdf2`, `Hkdf`), authenticated encryption (`AesGcm`), signatures (`Ed25519`), key agreement (`X25519`), OS CSPRNG (`Crypto`), and `Hex`/`Base64` codecs. No dependency permission required.

SHA-256, SHA-512, and PBKDF2 accelerate via system `libcrypto` when available and fall back transparently to pure Jolt.

## Import

```ts
import {
  AesGcm,
  Base64,
  Crypto,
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
} from "std/crypto";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `CryptoError` | Implements `Error` (`message: string`); returned by fallible crypto and codec calls |
| `Ed25519KeyPair` | `{ publicKey: Bytes; privateKey: Bytes }` (32-byte raw keys) |
| `X25519KeyPair` | `{ publicKey: Bytes; privateKey: Bytes }` (32-byte raw keys) |

## Functions & Methods

### `Sha256` and `Sha512`

| Signature | Description |
| --- | --- |
| `Sha256.hash(text: string): string` | 64-char lowercase hex SHA-256 digest of UTF-8 text |
| `Sha256.bytes(data: Bytes): Bytes` | Raw 32-byte SHA-256 digest |
| `Sha256.hmac(key: string, data: string): string` | Lowercase hex HMAC-SHA256 |
| `Sha256.hmacBytes(key: Bytes, data: Bytes): Bytes` | Raw 32-byte HMAC-SHA256 |
| `Sha512.hash(text: string): string` | 128-char lowercase hex SHA-512 digest |
| `Sha512.bytes(data: Bytes): Bytes` | Raw 64-byte SHA-512 digest |
| `Sha512.hmac(key: string, data: string): string` | Lowercase hex HMAC-SHA512 |
| `Sha512.hmacBytes(key: Bytes, data: Bytes): Bytes` | Raw 64-byte HMAC-SHA512 |

### `Crypto`

| Signature | Description |
| --- | --- |
| `Crypto.randomBytes(count: number): Bytes` | OS CSPRNG bytes (`getrandom` on Linux/Android, `arc4random_buf` on macOS/iOS, `BCryptGenRandom` on Windows) |
| `Crypto.uuid(): string` | Random RFC 4122 UUIDv4 string from OS CSPRNG |
| `Crypto.secureEqual(a: Bytes, b: Bytes): boolean` | Constant-time byte comparison |
| `Crypto.secureEqualText(a: string, b: string): boolean` | Constant-time UTF-8 string comparison |

### `Pbkdf2` and `Hkdf`

| Signature | Description |
| --- | --- |
| `Pbkdf2.sha256(password: Bytes, salt: Bytes, iterations: number, length: number): Result<Bytes, CryptoError>` | PBKDF2-HMAC-SHA256 password key derivation |
| `Pbkdf2.sha512(password: Bytes, salt: Bytes, iterations: number, length: number): Result<Bytes, CryptoError>` | PBKDF2-HMAC-SHA512 password key derivation |
| `Hkdf.sha256(ikm: Bytes, salt: Bytes, info: Bytes, length: number): Result<Bytes, CryptoError>` | RFC 5869 HKDF-SHA256 extract + expand |
| `Hkdf.sha512(ikm: Bytes, salt: Bytes, info: Bytes, length: number): Result<Bytes, CryptoError>` | RFC 5869 HKDF-SHA512 extract + expand |
| `Hkdf.extractSha256` / `Hkdf.expandSha256` / `Hkdf.extractSha512` / `Hkdf.expandSha512` | Separate HKDF extract and expand stages |

### `AesGcm`

| Signature | Description |
| --- | --- |
| `AesGcm.encrypt(key: Bytes, nonce: Bytes, plaintext: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>` | AES-256-GCM encryption (32-byte key, unique 12-byte nonce); appends 16-byte GCM auth tag |
| `AesGcm.decrypt(key: Bytes, nonce: Bytes, ciphertextAndTag: Bytes, aad: Bytes? = null): Result<Bytes, CryptoError>` | Verifies tag and AAD, then decrypts; returns `Err` on tampering |

### `Ed25519` and `X25519`

| Signature | Description |
| --- | --- |
| `Ed25519.generate(): Result<Ed25519KeyPair, CryptoError>` | Generates a 32-byte Ed25519 key pair |
| `Ed25519.publicKey(privateKey: Bytes): Result<Bytes, CryptoError>` | Derives 32-byte public key from 32-byte private seed |
| `Ed25519.sign(privateKey: Bytes, message: Bytes): Result<Bytes, CryptoError>` | Produces 64-byte RFC 8032 signature |
| `Ed25519.verify(publicKey: Bytes, message: Bytes, signature: Bytes): Result<boolean, CryptoError>` | Verifies signature |
| `X25519.generate(): Result<X25519KeyPair, CryptoError>` | Generates a Curve25519 key pair |
| `X25519.publicKey(privateKey: Bytes): Result<Bytes, CryptoError>` | Derives 32-byte public key |
| `X25519.sharedSecret(privateKey: Bytes, peerPublicKey: Bytes): Result<Bytes, CryptoError>` | Computes 32-byte Diffie-Hellman shared secret (expand via `Hkdf` before encrypting) |

### `Hex` and `Base64`

| Signature | Description |
| --- | --- |
| `Hex.encode(bytes: Bytes): string` | Encodes bytes as lowercase hexadecimal |
| `Hex.decode(text: string): Result<Bytes, CryptoError>` | Decodes hex string (rejects odd length or invalid digits) |
| `Base64.encode(bytes: Bytes): string` | Standard RFC 4648 Base64 with `=` padding |
| `Base64.decode(text: string): Result<Bytes, CryptoError>` | Decodes standard Base64 |
| `Base64.encodeUrl(bytes: Bytes): string` | URL-safe Base64URL (`-` and `_`, unpadded) |
| `Base64.decodeUrl(text: string): Result<Bytes, CryptoError>` | Decodes padded or unpadded Base64URL |

## Example

```ts
import {
  AesGcm,
  Base64,
  Crypto,
  Ed25519,
  Sha256,
  Sha512,
} from "std/crypto";
import { Utf8 } from "std/io";

function main(): Result<void, Error> {
  const hash = Sha512.hash("jolt");
  const sig = Sha256.hmac("top-secret", "payload");
  const valid = Crypto.secureEqualText(Sha256.hmac("top-secret", "payload"), sig);

  const key = Crypto.randomBytes(32);
  const nonce = Crypto.randomBytes(12);
  const sealed = try AesGcm.encrypt(key, nonce, Utf8.encode("secret"), null);
  const opened = try AesGcm.decrypt(key, nonce, sealed, null);

  const kp = try Ed25519.generate();
  const edSig = try Ed25519.sign(kp.privateKey, opened);
  const edOk = try Ed25519.verify(kp.publicKey, opened, edSig);

  const encoded = Base64.encodeUrl(Crypto.randomBytes(24));
  const decoded = try Base64.decodeUrl(encoded);
  console.log(`${Crypto.uuid()} ${hash.byteLength} ${valid} ${edOk} ${decoded.length}`);
  return Ok();
}
```
