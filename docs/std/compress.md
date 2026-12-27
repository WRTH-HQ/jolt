# Module `std/compress`

```ts
import { Checksum, CompressError, Deflate, Gzip, Zlib } from "std/compress";
```

`std/compress` implements RFC 1951 deflate compression and decompression, RFC 1950 zlib streams, RFC 1952 gzip streams, and the IEEE CRC-32 and Adler-32 checksums in pure Jolt. Because it requires no system `libz` installation, compressed assets, HTTP bodies, and archive payloads behave identically across Linux, macOS, Windows, and Android builds.

## Gzip and zlib framing

Most wire protocols and files wrap raw deflate data with a header and an integrity checksum. `Gzip.compress` and `Gzip.decompress` follow RFC 1952, which is the format used by `.gz` files and `Content-Encoding: gzip` HTTP responses. `Gzip.decompress` parses optional header fields such as original filenames and comments, supports concatenated multi-member gzip streams, and verifies both the trailing CRC-32 checksum and uncompressed length.

`Zlib.compress` and `Zlib.decompress` follow RFC 1950, attaching a two-byte zlib header and a four-byte big-endian Adler-32 trailer. Use zlib when interoperating with formats such as PNG image chunks, Git packfiles, or protocols that specify `Content-Encoding: deflate` with zlib framing.

Every decompression routine returns `Result<Bytes, CompressError>`, rejecting truncated inputs, invalid headers, unsupported flags, and mismatched checksums without trapping.

```ts
import { Gzip, Zlib } from "std/compress";
import { Utf8 } from "std/io";

function main(): void {
  const raw = Utf8.encode("jolt compression payload ".repeat(16));

  const gz = Gzip.compress(raw);
  const unpacked = Gzip.decompress(gz);
  if (unpacked.ok) {
    const text = Utf8.decode(unpacked.value);
    if (text.ok) {
      console.log(`gzip: ${raw.length} -> ${gz.length} bytes, ok=${text.value.byteLength === raw.length}`);
    }
  }

  const z = Zlib.compress(raw);
  const restored = Zlib.decompress(z);
  if (restored.ok) {
    console.log(`zlib: ${raw.length} -> ${z.length} bytes, ok=${restored.value.length === raw.length}`);
  }
}
```

## Raw deflate and checksums

When a container format supplies its own header and checksum (such as ZIP entries or custom RPC frames), call `Deflate.compress` and `Deflate.decompress` directly. `Deflate.decompress` decodes stored, fixed-Huffman, and dynamic-Huffman blocks produced by any RFC 1951 compliant encoder. `Deflate.compress` combines LZ77 hash-chain matching with fixed-Huffman encoding and automatically falls back to stored blocks when input bytes are incompressible so payloads do not inflate unnecessarily.

`Checksum.crc32` computes the standard IEEE 802.3 32-bit cyclic redundancy check, and `Checksum.adler32` computes the RFC 1950 rolling checksum over any `Bytes` buffer.

```ts
import { Checksum, Deflate } from "std/compress";
import { Utf8 } from "std/io";

function main(): void {
  const sample = Utf8.encode("123456789");
  console.log(`crc32=${Checksum.crc32(sample)}`);
  console.log(`adler32=${Checksum.adler32(sample)}`);

  const compressed = Deflate.compress(sample);
  const inflated = Deflate.decompress(compressed);
  if (inflated.ok) {
    console.log(`restored=${inflated.value.length}`);
  }
}
```

See [`std/http`](http.md) for automatic `gzip` response decoding in `Http.fetch`, and [`std/fs`](fs.md) for reading and writing compressed files.
