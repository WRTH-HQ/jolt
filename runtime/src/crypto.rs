//! Cryptographic hashing, HMAC, OS CSPRNG, hex, and base64 for `std/crypto`.
// projects #the-standard-library

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Read;
use std::ptr;
use std::slice;

use crate::array;
use crate::string::{self, JoltString};

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

fn succeed() {
    FAILED.set(false);
}

fn fail(message: &str) {
    FAILED.set(true);
    ERROR.with(|last| message.clone_into(&mut last.borrow_mut()));
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_digest(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).next_multiple_of(64));
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256_digest(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block_key = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256_digest(key);
        block_key[..32].copy_from_slice(&hashed);
    } else {
        block_key[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for byte in block_key {
        inner.push(byte ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha256_digest(&inner);

    let mut outer = [0u8; 64 + 32];
    for (i, byte) in block_key.iter().enumerate() {
        outer[i] = byte ^ 0x5c;
    }
    outer[64..].copy_from_slice(&inner_hash);
    sha256_digest(&outer)
}

fn encode_hex(bytes: &[u8]) -> Vec<u8> {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    let mut out = Vec::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(TABLE[(b >> 4) as usize]);
        out.push(TABLE[(b & 0x0f) as usize]);
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_hex(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    if !input.len().is_multiple_of(2) {
        return Err("hex string must have an even length");
    }
    let mut out = Vec::with_capacity(input.len() / 2);
    for pair in input.chunks_exact(2) {
        let hi = hex_nibble(pair[0]).ok_or("invalid hex character")?;
        let lo = hex_nibble(pair[1]).ok_or("invalid hex character")?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn encode_base64(bytes: &[u8]) -> Vec<u8> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize]);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize]);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize]
        } else {
            b'='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize]
        } else {
            b'='
        });
    }
    out
}

fn base64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some(u32::from(b - b'A')),
        b'a'..=b'z' => Some(u32::from(b - b'a' + 26)),
        b'0'..=b'9' => Some(u32::from(b - b'0' + 52)),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_base64(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    let filtered: Vec<u8> = input
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if filtered.is_empty() {
        return Ok(Vec::new());
    }
    if !filtered.len().is_multiple_of(4) {
        return Err("base64 length must be a multiple of 4");
    }
    let mut out = Vec::with_capacity((filtered.len() / 4) * 3);
    for (chunk_idx, chunk) in filtered.chunks_exact(4).enumerate() {
        let is_last = (chunk_idx + 1) * 4 == filtered.len();
        let a = base64_val(chunk[0]).ok_or("invalid base64 character")?;
        let b = base64_val(chunk[1]).ok_or("invalid base64 character")?;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err("invalid base64 padding");
            }
            out.push(((a << 2) | (b >> 4)) as u8);
        } else if chunk[3] == b'=' {
            if !is_last {
                return Err("invalid base64 padding");
            }
            let c = base64_val(chunk[2]).ok_or("invalid base64 character")?;
            let triple = (a << 18) | (b << 12) | (c << 6);
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
        } else {
            let c = base64_val(chunk[2]).ok_or("invalid base64 character")?;
            let d = base64_val(chunk[3]).ok_or("invalid base64 character")?;
            let triple = (a << 18) | (b << 12) | (c << 6) | d;
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
            out.push((triple & 0xff) as u8);
        }
    }
    Ok(out)
}

/// # Safety
/// `data..data+length` must be readable and `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_sha256_hex(
    data: *const u8,
    length: usize,
    out: *mut JoltString,
) {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    let digest = sha256_digest(bytes);
    let hex = encode_hex(&digest);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(string::new(&hex)) };
}

/// # Safety
/// `bytes` must be null or a live `Bytes` block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_sha256_bytes(bytes: *mut u8) -> *mut u8 {
    // SAFETY: caller promises null or live `Bytes` block.
    let slice = unsafe { array::as_bytes(bytes) };
    let digest = sha256_digest(slice);
    array::from_bytes(&digest)
}

/// # Safety
/// `key..key+key_len` and `data..data+data_len` must be readable, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_hmac_sha256_hex(
    key: *const u8,
    key_len: usize,
    data: *const u8,
    data_len: usize,
    out: *mut JoltString,
) {
    let key_slice = if key_len == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(key, key_len) }
    };
    let data_slice = if data_len == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, data_len) }
    };
    let digest = hmac_sha256_digest(key_slice, data_slice);
    let hex = encode_hex(&digest);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(string::new(&hex)) };
}

/// # Safety
/// `key` and `data` must be null or live `Bytes` blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_hmac_sha256_bytes(key: *mut u8, data: *mut u8) -> *mut u8 {
    // SAFETY: caller promises null or live `Bytes` blocks.
    let key_slice = unsafe { array::as_bytes(key) };
    let data_slice = unsafe { array::as_bytes(data) };
    let digest = hmac_sha256_digest(key_slice, data_slice);
    array::from_bytes(&digest)
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_crypto_random_bytes(count: f64) -> *mut u8 {
    if !count.is_finite() || count <= 0.0 {
        return array::from_bytes(&[]);
    }
    let n = (count as usize).min(16 * 1024 * 1024);
    let mut buf = vec![0u8; n];
    let mut file = File::open("/dev/urandom").expect("OS CSPRNG /dev/urandom is available");
    file.read_exact(&mut buf)
        .expect("OS CSPRNG provides requested random bytes");
    array::from_bytes(&buf)
}

/// # Safety
/// `bytes` must be null or a live `Bytes` block, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_to_hex(bytes: *mut u8, out: *mut JoltString) {
    // SAFETY: caller promises null or live `Bytes` block.
    let slice = unsafe { array::as_bytes(bytes) };
    let hex = encode_hex(slice);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(string::new(&hex)) };
}

/// # Safety
/// `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_from_hex(data: *const u8, length: usize) -> *mut u8 {
    let input = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    match decode_hex(input) {
        Ok(bytes) => {
            succeed();
            array::from_bytes(&bytes)
        }
        Err(msg) => {
            fail(msg);
            ptr::null_mut()
        }
    }
}

/// # Safety
/// `bytes` must be null or a live `Bytes` block, and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_to_base64(bytes: *mut u8, out: *mut JoltString) {
    // SAFETY: caller promises null or live `Bytes` block.
    let slice = unsafe { array::as_bytes(bytes) };
    let encoded = encode_base64(slice);
    // SAFETY: `out` is promised writable.
    unsafe { out.write(string::new(&encoded)) };
}

/// # Safety
/// `data..data+length` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_from_base64(data: *const u8, length: usize) -> *mut u8 {
    let input = if length == 0 {
        &[]
    } else {
        // SAFETY: caller guarantees readable slice.
        unsafe { slice::from_raw_parts(data, length) }
    };
    match decode_base64(input) {
        Ok(bytes) => {
            succeed();
            array::from_bytes(&bytes)
        }
        Err(msg) => {
            fail(msg);
            ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn jolt_crypto_has_error() -> u8 {
    u8::from(FAILED.get())
}

/// # Safety
/// `out` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jolt_crypto_error(out: *mut JoltString) {
    let error = ERROR.with(|last| string::new(last.borrow().as_bytes()));
    // SAFETY: `out` is promised writable.
    unsafe { out.write(error) };
}

#[cfg(test)]
mod tests {
    use super::{
        decode_base64, decode_hex, encode_base64, encode_hex, hmac_sha256_digest, sha256_digest,
    };

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            String::from_utf8(encode_hex(&sha256_digest(b""))).unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            String::from_utf8(encode_hex(&sha256_digest(b"abc"))).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hmac_sha256_matches_rfc4231() {
        let mac = hmac_sha256_digest(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            String::from_utf8(encode_hex(&mac)).unwrap(),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn hex_and_base64_roundtrip() {
        let data = b"hello jolt\x00\xff";
        assert_eq!(decode_hex(&encode_hex(data)).unwrap(), data);
        assert_eq!(decode_base64(&encode_base64(data)).unwrap(), data);
        assert!(decode_hex(b"abc").is_err());
        assert!(decode_base64(b"!!!").is_err());
    }
}
