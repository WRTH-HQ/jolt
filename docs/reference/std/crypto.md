# Module `std/crypto`

> **Security notice:** Jolt's pure-Jolt cryptography, X.509, and TLS implementations are verified against RFC/NIST/FIPS test vectors and OpenSSL 3 interoperability tests, but have **not** yet undergone an independent third-party cryptographic or side-channel audit. Bugs or timing side channels may still exist; evaluate accordingly before relying on them for high-risk production workloads.

Pure-Jolt cryptography with hardware acceleration (x86-64 AES-NI/PCLMULQDQ/SHA-NI/AVX2 and ARM64 Crypto Extensions/NEON) and zero external `libcrypto` or `libssl` runtime dependencies. Includes hashing (`Sha256`, `Sha384`, `Sha512`, `Sha3_256`, `Sha3_512`, `Shake128`, `Shake256`, `Blake2b`, `Blake3`), streaming `Hmac`, KDFs and password hashing (`Pbkdf2`, `Hkdf`, `Argon2id`, `Scrypt`), symmetric ciphers and AEADs (`AesGcm`, `Aes128Gcm`, `AesCtr`, `AesCbc`, `ChaCha20Poly1305`, `XChaCha20Poly1305`), elliptic curves and RSA (`Ed25519`, `X25519`, `Ed448`, `X448`, `P256`, `P384`, `P521`, `Secp256k1`, `Rsa`), post-quantum hybrid KEM (`MlKem768`, `X25519MlKem768`), X.509 PKI (`Pem`, `X509`), OS CSPRNG (`Crypto`), and `Hex`/`Base64` codecs. No dependency permission required.

Low-level sans-I/O TLS 1.2 / 1.3 and QUIC cryptographic hooks live in `std/crypto/tls`.

## Import

```ts
import {
  Aes128Gcm,
  AesCbc,
  AesCtr,
  AesGcm,
  Argon2id,
  Base64,
  Blake2b,
  Blake3,
  ChaCha20Poly1305,
  Crypto,
  CryptoError,
  Ed25519,
  Ed448,
  Hex,
  Hkdf,
  Hmac,
  MlKem768,
  P256,
  P384,
  P521,
  Pbkdf2,
  Pem,
  Rsa,
  Scrypt,
  Secp256k1,
  Sha256,
  Sha384,
  Sha3_256,
  Sha3_512,
  Sha512,
  Shake128,
  Shake256,
  X25519,
  X25519MlKem768,
  X448,
  X509,
  XChaCha20Poly1305,
} from "std/crypto";
import { Tls } from "std/crypto/tls";
```

## Types & Errors

Each algorithm namespace exports its own nested types, enums, and stateful classes alongside its functions:

| Type | Fields / Description |
| --- | --- |
| `CryptoError` | Implements `Error` (`message: string`); returned by fallible crypto, X.509, TLS, and codec calls |
| `Sha256.Hasher` / `Sha384.Hasher` / `Sha512.Hasher` | Streaming SHA-2 hashers (`.update(data)`, `.updateText(text)`, `.digest()`, `.digestHex()`, `.reset()`) |
| `Sha3_256.Hasher` / `Sha3_512.Hasher` / `Shake128.Hasher` / `Shake256.Hasher` | Streaming Keccak/SHA-3/SHAKE hashers (`.update`, `.updateText`, `.digest`, `.digestHex`, `.squeeze(len)`, `.reset`) |
| `Blake2b.Hasher` / `Blake3.Hasher` | Streaming BLAKE2b and BLAKE3 hashers (`.update`, `.updateText`, `.digest`, `.digestHex`, `.reset`, plus `.squeeze(len)` on `Blake3.Hasher`) |
| `Ed25519.KeyPair` / `X25519.KeyPair` | `{ publicKey: Bytes; privateKey: Bytes }` (32-byte raw keys) |
| `Ed448.KeyPair` / `X448.KeyPair` | `{ publicKey: Bytes; privateKey: Bytes }` (57-byte Ed448 / 56-byte X448 raw keys) |
| `P256.KeyPair` / `P384.KeyPair` / `P521.KeyPair` / `Secp256k1.KeyPair` | `{ publicKey: Bytes; privateKey: Bytes }` (uncompressed SEC1 public key, fixed-width big-endian scalar) |
| `Rsa.PublicKey` / `Rsa.PrivateKey` / `Rsa.CrtPrivateKey` | Big-endian unsigned modulus `n`, exponent `e`, private exponent `d`, and optional CRT parameters (`p`, `q`, `dp`, `dq`, `qinv`) |
| `Rsa.Hash` | `Rsa.Hash.Sha256`, `Rsa.Hash.Sha384`, `Rsa.Hash.Sha512` |
| `MlKem768.KeyPair` / `MlKem768.Encapsulation` / `X25519MlKem768.KeyPair` / `X25519MlKem768.Encapsulation` | Post-quantum FIPS 203 ML-KEM-768 and hybrid X25519+ML-KEM-768 key pairs and encapsulations |
| `Argon2id.Options` | `{ memoryKiB: number?; timeCost: number?; parallelism: number?; hashLength: number?; secret: Bytes?; associatedData: Bytes? }` |
| `Scrypt.Options` | `{ cost: number?; blockSize: number?; parallelism: number?; length: number? }` |
| `Pem.Block` | `{ label: string; der: Bytes }` |
| `X509.KeyKind` | `X509.KeyKind.P256`, `X509.KeyKind.P384`, `X509.KeyKind.P521`, `X509.KeyKind.Ed25519`, `X509.KeyKind.Ed448`, `X509.KeyKind.Rsa` |
| `X509.SignatureAlgorithm` | Parsed certificate signature algorithm enum |
| `X509.Cert` / `X509.PrivateKey` | Parsed X.509 certificate and private key structures |
| `X509.CertOptions` | `{ commonName: string; dnsNames: string[]?; ipAddresses: string[]?; validDays: number?; isCa: boolean?; keyKind: X509.KeyKind? }` |
| `X509.GeneratedCert` | `{ certDer: Bytes; certPem: string; keyDer: Bytes; keyPem: string; privateKey: X509.PrivateKey }` |

## Functions & Methods

### Hashes & Streaming Hashers

| Signature | Description |
| --- | --- |
| `Sha256.hash(text)` / `Sha256.bytes(data)` / `Sha256.hmac(key, data)` / `Sha256.hmacBytes(key, data)` / `Sha256.hasher()` | One-shot SHA-256, HMAC-SHA256, and streaming `Sha256.Hasher` |
| `Sha384.hash(text)` / `Sha384.bytes(data)` / `Sha384.hmac(key, data)` / `Sha384.hmacBytes(key, data)` / `Sha384.hasher()` | One-shot SHA-384, HMAC-SHA384, and streaming `Sha384.Hasher` |
| `Sha512.hash(text)` / `Sha512.bytes(data)` / `Sha512.hmac(key, data)` / `Sha512.hmacBytes(key, data)` / `Sha512.hasher()` | One-shot SHA-512, HMAC-SHA512, and streaming `Sha512.Hasher` |
| `Sha3_256.hash` / `Sha3_256.bytes` / `Sha3_256.hasher()` / `Sha3_512.hash` / `Sha3_512.bytes` / `Sha3_512.hasher()` | FIPS 202 SHA3-256 and SHA3-512 |
| `Shake128.bytes(data, outLen)` / `Shake128.hasher()` / `Shake256.bytes(data, outLen)` / `Shake256.hasher()` | FIPS 202 extendable-output functions (XOF) |
| `Blake2b.bytes(data, length = 64)` / `Blake2b.hash(text, length = 64)` / `Blake2b.keyed(key, data, length = 64)` / `Blake2b.hasher(length = 64, key = null)` | RFC 7693 BLAKE2b (1–64 byte digest, optional 1–64 byte MAC key) and streaming `Blake2b.Hasher` |
| `Blake3.bytes(data, length = 32)` / `Blake3.hash(text)` / `Blake3.keyed(key32, data, length = 32)` / `Blake3.deriveKey(context, material, length = 32)` / `Blake3.hasher()` / `Blake3.keyedHasher(key32)` / `Blake3.deriveKeyHasher(context)` | BLAKE3 hash, keyed MAC, KDF, XOF, and streaming `Blake3.Hasher` |
| `Hmac.sha256(key)` / `Hmac.sha384(key)` / `Hmac.sha512(key)` | Streaming HMAC with `.update(data)`, `.digest()`, `.digestHex()`, `.verify(tag)` |

### `Crypto`

| Signature | Description |
| --- | --- |
| `Crypto.randomBytes(count: number): Bytes` | OS CSPRNG bytes (`getrandom` on Linux/Android, `arc4random_buf` on macOS/iOS, `BCryptGenRandom` on Windows) |
| `Crypto.uuid(): string` | Random RFC 4122 UUIDv4 string from OS CSPRNG |
| `Crypto.secureEqual(a: Bytes, b: Bytes): boolean` | Constant-time byte comparison |
| `Crypto.secureEqualText(a: string, b: string): boolean` | Constant-time UTF-8 string comparison |

### KDFs & Password Hashing

| Signature | Description |
| --- | --- |
| `Pbkdf2.sha256(password, salt, iterations, length)` / `Pbkdf2.sha512(...)` | PBKDF2-HMAC-SHA256 / SHA512 |
| `Hkdf.sha256(ikm, salt, info, length)` / `Hkdf.sha384(...)` / `Hkdf.sha512(...)` | RFC 5869 HKDF extract + expand (plus separate `extract*` and `expand*` functions) |
| `Argon2id.derive(password, salt, options?: Argon2id.Options)` | RFC 9106 Argon2id raw key derivation |
| `Argon2id.hash(password, options?: Argon2id.Options)` / `Argon2id.verify(password, phcHash)` | PHC-formatted Argon2id password hashing and constant-time verification |
| `Scrypt.derive(password, salt, options?: Scrypt.Options)` | RFC 7914 Scrypt key derivation |

### Symmetric Ciphers & AEADs

| Signature | Description |
| --- | --- |
| `AesGcm.encrypt(key32, nonce12, plaintext, aad?)` / `AesGcm.decrypt(...)` | AES-256-GCM authenticated encryption (appends 16-byte tag) |
| `Aes128Gcm.encrypt(key16, nonce12, plaintext, aad?)` / `Aes128Gcm.decrypt(...)` | AES-128-GCM authenticated encryption |
| `ChaCha20Poly1305.encrypt(key32, nonce12, plaintext, aad?)` / `ChaCha20Poly1305.decrypt(...)` | RFC 8439 ChaCha20-Poly1305 AEAD |
| `XChaCha20Poly1305.encrypt(key32, nonce24, plaintext, aad?)` / `XChaCha20Poly1305.decrypt(...)` | Extended-nonce (24-byte) XChaCha20-Poly1305 AEAD |
| `AesCtr.encrypt(key, iv16, data)` / `AesCtr.decrypt(key, iv16, data)` | AES-128/192/256-CTR stream cipher |
| `AesCbc.encrypt(key, iv16, plaintext)` / `AesCbc.decrypt(key, iv16, ciphertext)` | AES-128/192/256-CBC with constant-time PKCS#7 padding (`encryptRaw`/`decryptRaw` for unpadded blocks) |

### Asymmetric Cryptography & Post-Quantum KEM

| Signature | Description |
| --- | --- |
| `Ed25519` / `Ed448` | `.generate()`, `.publicKey(priv)`, `.sign(priv, msg)`, `.verify(pub, msg, sig)` (RFC 8032) |
| `X25519` / `X448` | `.generate()`, `.publicKey(priv)`, `.sharedSecret(priv, peerPub)` (RFC 7748) |
| `P256` / `P384` / `P521` | `.generate()`, `.publicKey(priv)`, `.sharedSecret(priv, peerPub)`, `.sign(priv, msg)`, `.verify(pub, msg, derSig)` |
| `Secp256k1` | `.generate()`, `.publicKey(priv)`, `.publicKeyCompressed(priv)`, `.sharedSecret(priv, peerPub)`, `.sign(priv, msg)`, `.verify(pub, msg, derSig)` |
| `Rsa` | `.generate(bits = 2048)` (2048/3072/4096-bit CRT keygen), `.signPss` / `.signPssCrt` / `.verifyPss`, `.signPkcs1` / `.signPkcs1Crt` / `.verifyPkcs1`, `.encryptOaep` / `.decryptOaep` / `.decryptOaepCrt` |
| `MlKem768` / `X25519MlKem768` | `.generate()`, `.encapsulate(pub)`, `.decapsulate(priv, ct)` (FIPS 203 ML-KEM-768 and TLS hybrid X25519MLKEM768) |

### X.509 PKI & PEM (`Pem`, `X509`)

| Signature | Description |
| --- | --- |
| `Pem.encode(label, der)` / `Pem.decode(pem)` / `Pem.decodeAll(pem)` | PEM block encoding and decoding |
| `X509.parseCert(pem)` / `X509.parseCertDer(der)` / `X509.parseCerts(pem)` | Parse X.509 v3 certificates (RSA, P-256, P-384, P-521, Ed25519, Ed448) |
| `X509.parseKey(pem)` / `X509.parseEncryptedKey(pem, password)` | Parse PKCS#8 / SEC1 / PKCS#1 private keys and PBES2-encrypted PKCS#8 PEM keys (PBKDF2 or Scrypt + AES-CBC) |
| `X509.encodeKeyPem(priv)` / `X509.encryptKeyPem(priv, password)` | Export PKCS#8 PEM and PBES2-encrypted PKCS#8 PEM private keys |
| `X509.matchesKey(cert, priv)` | Check whether a certificate matches a private key |
| `X509.verifyChain(chainDers, roots, hostname, nowUnixSec)` | Full chain verification: signatures, validity window, CA `BasicConstraints`/`pathLenConstraint`, `KeyUsage`, `ExtendedKeyUsage`, `NameConstraints`, and SAN/CN hostname matching |
| `X509.systemRoots()` | Load OS trust store (Linux CA bundles, macOS Keychain via `Security.framework`, Windows `CryptoAPI`) |
| `X509.createSelfSigned(options: X509.CertOptions)` / `X509.createCsr(commonName, priv, dnsNames?)` | Generate self-signed X.509 v3 certificates and PKCS#10 CSRs in pure Jolt |

### Low-Level TLS & QUIC (`std/crypto/tls`)

| Signature | Description |
| --- | --- |
| `Tls.client(options: Tls.ClientOptions)` | Creates a sans-I/O `Tls.Conn` client (TLS 1.3 + TLS 1.2, X25519MLKEM768/X25519/X448/P-256/P-384/P-521, ALPN, mTLS, `groups`, `ticket`, opt-in 0-RTT `earlyData`, `quicTransportParams`) |
| `Tls.server(options: Tls.ServerOptions)` | Creates a sans-I/O `Tls.Conn` server (multi-domain `selectCert` SNI callback returning `Tls.ServerIdentity?`, TLS 1.3 & TLS 1.2 stateless `ticketKey`, opt-in 0-RTT `maxEarlyData`, `quicTransportParams`, mTLS) |
| `Tls.Conn` | `.receive(bytes)`, `.takeOutbound()`, `.write(plain)`, `.read(max)`, `.isEstablished()`, `.version()`, `.cipher()`, `.group()`, `.alpn()`, `.serverName()`, `.isResumed()`, `.tickets()`, `.earlyDataAccepted()`, `.takeEarlyData()`, `.peerQuicTransportParams()`, `.exportQuicSecrets()`, `.exportKeyingMaterial(label, context, length)`, `.closeNotify()`, `.wipeSecrets()` |
| `Tls.deriveQuicInitialSecrets(dcid)` / `Tls.deriveQuicKeys(suite, secret)` / `Tls.quicHeaderMask(suite, hpKey, sample)` | RFC 9001 QUIC v1 Initial keys, packet protection key/IV/HP derivation, and 5-byte AES-ECB / ChaCha20 header protection masks |
| `Tls.Version`, `Tls.Cipher`, `Tls.Group`, `Tls.Ticket`, `Tls.SessionState`, `Tls.QuicKeys`, `Tls.QuicInitialSecrets`, `Tls.QuicSecrets` | Protocol metadata, ticket, session handoff, and QUIC key types |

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
  Argon2id,
  Base64,
  Blake3,
  Crypto,
  Ed25519,
  Sha512,
} from "std/crypto";
import { Utf8 } from "std/io";

function main(): Result<void, Error> {
  const hash = Sha512.hash("jolt");
  const b3 = Blake3.hash("jolt");

  const key = Crypto.randomBytes(32);
  const nonce = Crypto.randomBytes(12);
  const sealed = try AesGcm.encrypt(key, nonce, Utf8.encode("secret"), null);
  const opened = try AesGcm.decrypt(key, nonce, sealed, null);

  const kp = try Ed25519.generate();
  const edSig = try Ed25519.sign(kp.privateKey, opened);
  const edOk = try Ed25519.verify(kp.publicKey, opened, edSig);

  const phc = try Argon2id.hash("passphrase", { memoryKiB: 1024, timeCost: 1 });
  const pwOk = try Argon2id.verify("passphrase", phc);

  const encoded = Base64.encodeUrl(Crypto.randomBytes(24));
  const decoded = try Base64.decodeUrl(encoded);
  console.log(`${Crypto.uuid()} ${hash.byteLength} ${b3.byteLength} ${edOk} ${pwOk} ${decoded.length}`);
  return Ok();
}
```
