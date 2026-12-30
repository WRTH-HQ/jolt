# Module `std/compress`

Pure-Jolt RFC 1951 deflate, RFC 1950 zlib, RFC 1952 gzip compression/decompression, and IEEE CRC-32 and Adler-32 checksums with no external `libz` dependency. No dependency permission required.

## Import

```ts
import { Checksum, CompressError, Deflate, Gzip, Zlib } from "std/compress";
```

## Types & Errors

| Type | Fields / Description |
| --- | --- |
| `CompressError` | Implements `Error` (`message: string`); returned by decompression routines on truncated input, invalid headers, unsupported flags, or checksum mismatch |

## Functions & Methods

### `Gzip` (RFC 1952)

| Signature | Description |
| --- | --- |
| `Gzip.compress(data: Bytes): Bytes` | Compresses `data` with gzip header, CRC-32, and length trailer |
| `Gzip.decompress(data: Bytes): Result<Bytes, CompressError>` | Decompresses single- or multi-member gzip streams, verifying CRC-32 and uncompressed length |

### `Zlib` (RFC 1950)

| Signature | Description |
| --- | --- |
| `Zlib.compress(data: Bytes): Bytes` | Compresses `data` with 2-byte zlib header and 4-byte big-endian Adler-32 trailer |
| `Zlib.decompress(data: Bytes): Result<Bytes, CompressError>` | Decompresses zlib-framed data and verifies Adler-32 checksum |

### `Deflate` (RFC 1951)

| Signature | Description |
| --- | --- |
| `Deflate.compress(data: Bytes): Bytes` | Raw deflate compression (LZ77 hash-chain + fixed Huffman, with stored-block fallback for incompressible input) |
| `Deflate.decompress(data: Bytes): Result<Bytes, CompressError>` | Decodes stored, fixed-Huffman, and dynamic-Huffman RFC 1951 blocks |

### `Checksum`

| Signature | Description |
| --- | --- |
| `Checksum.crc32(data: Bytes): u32` | Computes IEEE 802.3 CRC-32 checksum |
| `Checksum.adler32(data: Bytes): u32` | Computes RFC 1950 Adler-32 rolling checksum |

## Example

```ts
import { Checksum, Deflate, Gzip, Zlib } from "std/compress";
import { Utf8 } from "std/io";

function main(): Result<void, Error> {
  const raw = Utf8.encode("jolt compression payload ".repeat(8));

  const gz = Gzip.compress(raw);
  const unpacked = try Gzip.decompress(gz);
  const z = Zlib.compress(raw);
  const restored = try Zlib.decompress(z);
  const def = Deflate.compress(raw);
  const inflated = try Deflate.decompress(def);

  console.log(
    `crc32=${Checksum.crc32(raw)} adler32=${Checksum.adler32(raw)} ` +
    `sizes=${unpacked.length}/${restored.length}/${inflated.length}`,
  );
  return Ok();
}
```
