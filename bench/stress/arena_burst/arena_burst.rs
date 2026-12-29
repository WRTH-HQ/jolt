use std::time::Instant;

#[derive(Clone, Copy)]
struct SpanRecord {
    start: u32,
    len: u32,
    kind: u32,
    hash: u32,
}

impl SpanRecord {
    const ZERO: Self = Self {
        start: 0,
        len: 0,
        kind: 0,
        hash: 0,
    };
}

struct ScratchArena {
    tokens: Vec<u32>,
    spans: Vec<SpanRecord>,
}

impl ScratchArena {
    fn new() -> Self {
        Self {
            tokens: Vec::with_capacity(1024),
            spans: Vec::with_capacity(512),
        }
    }

    fn reset(&mut self) {
        self.tokens.clear();
        self.spans.clear();
    }
}

fn fill_tokens(buf: &mut [u32], seed: u32) -> u32 {
    let mut h = seed.wrapping_add(2_166_136_261);
    for (i, slot) in buf.iter_mut().enumerate() {
        h = (h ^ ((i as u32) + 1)).wrapping_mul(16_777_619);
        *slot = h;
    }
    h
}

fn fill_spans(spans: &mut [SpanRecord], tokens: &[u32], seed: u32) -> u64 {
    let n = tokens.len();
    let mut acc: u64 = 0;
    for (i, slot) in spans.iter_mut().enumerate() {
        let t = tokens[i % n];
        let h = (t ^ seed).wrapping_mul(2_654_435_761);
        let rec = SpanRecord {
            start: (i as u32) * 4,
            len: (t & 31) + 1,
            kind: seed.wrapping_add(i as u32) & 7,
            hash: h,
        };
        *slot = rec;
        acc += rec.hash as u64 + rec.len as u64 + rec.kind as u64;
    }
    acc
}

fn run_batch(arena: &mut ScratchArena, b: u32) -> u64 {
    let n0 = (64 + ((b.wrapping_mul(13)) & 63)) as usize;
    let n1 = (64 + ((b.wrapping_mul(29)) & 63)) as usize;
    let n2 = (64 + ((b.wrapping_mul(43)) & 63)) as usize;
    let n3 = (64 + ((b.wrapping_mul(59)) & 63)) as usize;

    let m0 = (16 + ((b.wrapping_mul(7)) & 31)) as usize;
    let m1 = (16 + ((b.wrapping_mul(11)) & 31)) as usize;
    let m2 = (16 + ((b.wrapping_mul(17)) & 31)) as usize;
    let m3 = (16 + ((b.wrapping_mul(23)) & 31)) as usize;

    arena.tokens.resize(n0 + n1 + n2 + n3, 0);
    arena.spans.resize(m0 + m1 + m2 + m3, SpanRecord::ZERO);

    let (t0, rest) = arena.tokens.split_at_mut(n0);
    let (t1, rest) = rest.split_at_mut(n1);
    let (t2, t3) = rest.split_at_mut(n2);

    let (r0, rest) = arena.spans.split_at_mut(m0);
    let (r1, rest) = rest.split_at_mut(m1);
    let (r2, r3) = rest.split_at_mut(m2);

    let mut acc: u64 = 0;
    acc += fill_tokens(t0, b.wrapping_add(1)) as u64;
    acc += fill_tokens(t1, b.wrapping_add(2)) as u64;
    acc += fill_tokens(t2, b.wrapping_add(3)) as u64;
    acc += fill_tokens(t3, b.wrapping_add(4)) as u64;

    acc += fill_spans(r0, t0, b.wrapping_add(11));
    acc += fill_spans(r1, t1, b.wrapping_add(22));
    acc += fill_spans(r2, t2, b.wrapping_add(33));
    acc += fill_spans(r3, t3, b.wrapping_add(44));
    acc
}

fn bench_stress_arena_burst() {
    let batches: u32 = 50_000;
    let total_ops: u64 = (batches as u64) * 8;
    let mut checksum: u64 = 0;

    let t0 = Instant::now();
    let mut arena = ScratchArena::new();
    for b in 0..batches {
        let digest = run_batch(&mut arena, b);
        checksum = (checksum + digest) % 1_000_000_007;
        arena.reset();
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let errors = if checksum == 471172686 { 0 } else { 1 };
    let ops_sec = if elapsed_ms > 0.0 { total_ops as f64 * 1000.0 / elapsed_ms } else { 0.0 };
    println!(
        "{{\"bench\":\"stress_arena_burst\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"checksum\":{}}}",
        total_ops, errors, elapsed_ms, ops_sec, checksum
    );
}

fn main() {
    bench_stress_arena_burst();
}
