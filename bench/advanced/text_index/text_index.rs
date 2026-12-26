use regex::Regex;
use std::collections::HashMap;
use std::collections::HashSet;
use std::time::Instant;

fn intersect_sorted(a: &[i32], b: &[i32]) -> Vec<i32> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(a[i]);
            i += 1;
            j += 1;
        } else if a[i] < b[j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn bench_text_index() {
    let base_words = [
        "server", "client", "socket", "latency", "cache", "index", "query", "thread",
        "memory", "buffer", "packet", "stream", "router", "worker", "parser", "engine",
        "metric", "vector", "matrix", "kernel", "signal", "handle", "future", "status",
        "header", "cookie", "crypto", "digest", "cipher", "schema", "record", "bucket",
        "region", "deploy", "commit", "branch", "module", "import", "export", "object",
        "string", "number", "filter", "sorted", "merged", "hashed", "packed", "framed",
        "secure", "verify", "decode", "encode", "listen", "accept", "closed", "active",
        "queued", "failed", "passed", "result", "option", "target", "source", "output",
    ];
    let mut vocab: Vec<String> = Vec::with_capacity(256);
    for i in 0..256 {
        let w = base_words[i % 64];
        if i / 64 == 0 {
            vocab.push(w.to_string());
        } else {
            vocab.push(format!("{}{}", w, i / 64));
        }
    }
    let num_docs = 40_000usize;
    let mut docs: Vec<String> = Vec::with_capacity(num_docs);
    let mut x: u32 = 1337;
    for d in 0..num_docs {
        let mut toks: Vec<String> = Vec::with_capacity(29);
        for _ in 0..28 {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            let w = &vocab[((x >> 8) % 256) as usize];
            toks.push(if x % 5 == 0 { w.to_uppercase() } else { w.clone() });
        }
        if d % 17 == 0 {
            toks.push(format!("err_code=E{}", 100 + (d % 900)));
        } else {
            toks.push("ok_status=200".to_string());
        }
        docs.push(toks.join(" "));
    }

    let t0 = Instant::now();
    let mut index: HashMap<String, Vec<i32>> = HashMap::with_capacity(512);
    let err_re = Regex::new(r"err_code=e([0-9]+)").unwrap();
    let mut regex_hits = 0usize;
    let mut total_postings = 0usize;
    for (d, doc) in docs.iter().enumerate() {
        let low = doc.to_lowercase();
        if err_re.is_match(&low) {
            regex_hits += 1;
        }
        let mut seen: HashSet<&str> = HashSet::with_capacity(32);
        for tok in low.split(' ') {
            if tok.is_empty() || !seen.insert(tok) {
                continue;
            }
            index.entry(tok.to_string()).or_default().push(d as i32);
            total_postings += 1;
        }
    }
    let mut query_hit_sum = 0usize;
    for q in 0..2000 {
        if let (Some(p1), Some(p2)) = (index.get(&vocab[q % 64]), index.get(&vocab[(q * 7 + 3) % 64])) {
            query_hit_sum += intersect_sorted(p1, p2).len();
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let expected_regex = (num_docs - 1) / 17 + 1;
    let errors = if regex_hits == expected_regex && total_postings > 1_000_000 && query_hit_sum > 0 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"text_index\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"postings\":{},\"regex_hits\":{},\"query_hits\":{}}}",
        num_docs, errors, elapsed_ms, num_docs as f64 * 1000.0 / elapsed_ms, total_postings, regex_hits, query_hit_sum
    );
}


fn main() {
    bench_text_index();
}
