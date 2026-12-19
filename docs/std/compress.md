[← `std/collections`](collections.md) · [`std` Index](README.md) · Next: [`std/crypto`](crypto.md)

# Module `std/compress`

```ts
import {
  CompressError,
  adler32,
  crc32,
  deflateRaw,
  gunzip,
  gzip,
  inflateRaw,
  zlibCompress,
  zlibDecompress,
} from "std/compress";
```

`std/compress` implements RFC 1951 deflate compression and decompression, RFC 1950 zlib streams, RFC 1952 gzip streams, and the IEEE CRC-32 and Adler-32 checksums in pure Jolt. Because it requires no system `libz` installation, compressed assets, HTTP bodies, and archive payloads behave identically across Linux, macOS, Windows, and Android builds.

## Gzip and zlib framing

Most wire protocols and files wrap raw deflate data with a header and an integrity checksum. `gzip` and `gunzip` follow RFC 1952, which is the format used by `.gz` files and `Content-Encoding: gzip` HTTP responses. `gunzip` parses optional header fields such as original filenames and comments, supports concatenated multi-member gzip streams, and verifies both the trailing CRC-32 checksum and uncompressed length.

`zlibCompress` and `zlibDecompress` follow RFC 1950, attaching a two-byte zlib header and a four-byte big-endian Adler-32 trailer. Use zlib when interoperating with formats such as PNG image chunks, Git packfiles, or protocols that specify `Content-Encoding: deflate` with zlib framing.

Every decompression routine returns `Result<Bytes, CompressError>`, rejecting truncated inputs, invalid headers, unsupported flags, and mismatched checksums without trapping.

```ts
import { gunzip, gzip, zlibCompress, zlibDecompress } from "std/compress";
import { TextDecoder, TextEncoder } from "std/io";

function main(): void {
  const raw = TextEncoder.encode("jolt compression payload ".repeat(16));

  const gz = gzip(raw);
  const unpacked = gunzip(gz);
  if (unpacked.ok) {
    const text = TextDecoder.decode(unpacked.value);
    if (text.ok) {
      console.log(`gzip: ${raw.length} -> ${gz.length} bytes, ok=${text.value.byteLength === raw.length}`);
    }
  }

  const z = zlibCompress(raw);
  const restored = zlibDecompress(z);
  if (restored.ok) {
    console.log(`zlib: ${raw.length} -> ${z.length} bytes, ok=${restored.value.length === raw.length}`);
  }
}
```

## Raw deflate and checksums

When a container format supplies its own header and checksum (such as ZIP entries or custom RPC frames), call `deflateRaw` and `inflateRaw` directly. `inflateRaw` decodes stored, fixed-Huffman, and dynamic-Huffman blocks produced by any RFC 1951 compliant encoder. `deflateRaw` combines LZ77 hash-chain matching with fixed-Huffman encoding and automatically falls back to stored blocks when input bytes are incompressible so payloads do not inflate unnecessarily.

`crc32` computes the standard IEEE 802.3 32-bit cyclic redundancy check, and `adler32` computes the RFC 1950 rolling checksum over any `Bytes` buffer.

```ts
import { adler32, crc32, deflateRaw, inflateRaw } from "std/compress";
import { TextEncoder } from "std/io";

function main(): void {
  const sample = TextEncoder.encode("123456789");
  console.log(`crc32=${crc32(sample)}`);
  console.log(`adler32=${adler32(sample)}`);

  const compressed = deflateRaw(sample);
  const inflated = inflateRaw(compressed);
  if (inflated.ok) {
    console.log(`restored=${inflated.value.length}`);
  }
}
```

See [`std/http`](http.md) for automatic `gzip` response decoding in `fetch`, and [`std/fs`](fs.md) for reading and writing compressed files.
