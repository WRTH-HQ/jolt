use serde::Serialize;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone)]
struct AggBucket {
    key: String,
    count: usize,
    sum: f64,
    min: f64,
    max: f64,
}

#[derive(Serialize)]
struct EtlSummaryRow {
    key: String,
    count: usize,
    sum: f64,
    avg: f64,
    min: f64,
    max: f64,
}

fn bench_etl_agg() {
    let regions = ["us-east", "us-west", "eu-west", "eu-cent", "ap-east", "ap-south", "sa-east", "af-west"];
    let categories = ["compute", "storage", "network", "database", "ml", "analytics", "security", "edge", "iot", "media"];
    let rows = 1_000_000usize;
    let mut csv = String::with_capacity(rows * 38);
    let mut x: u32 = 42;
    for i in 0..rows {
        if i > 0 {
            csv.push('\n');
        }
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let reg = regions[i % 8];
        let cat = categories[((x >> 8) % 10) as usize];
        let cents = 100 + (x % 50000);
        let dollars = cents / 100;
        let rem = cents % 100;
        let status = if x % 20 == 0 { 500 } else { 200 };
        use std::fmt::Write as _;
        let _ = write!(csv, "{},{},{},{}.{:02},{}", i, reg, cat, dollars, rem, status);
    }

    let t0 = Instant::now();
    let mut groups: HashMap<String, AggBucket> = HashMap::with_capacity(80);
    let mut kept = 0usize;
    for line in csv.split('\n') {
        let mut it = line.split(',');
        let _id = it.next();
        let reg = match it.next() { Some(s) => s, None => continue };
        let cat = match it.next() { Some(s) => s, None => continue };
        let amt_s = match it.next() { Some(s) => s, None => continue };
        let status = match it.next() { Some(s) => s, None => continue };
        if status != "200" {
            continue;
        }
        let amt: f64 = amt_s.parse().unwrap_or(0.0);
        let key = format!("{}:{}", reg, cat);
        groups
            .entry(key.clone())
            .and_modify(|g| {
                g.count += 1;
                g.sum += amt;
                if amt < g.min { g.min = amt; }
                if amt > g.max { g.max = amt; }
            })
            .or_insert(AggBucket { key, count: 1, sum: amt, min: amt, max: amt });
        kept += 1;
    }
    let mut list: Vec<AggBucket> = groups.into_values().collect();
    list.sort_by(|a, b| b.sum.partial_cmp(&a.sum).unwrap_or(Ordering::Equal));
    let top: Vec<EtlSummaryRow> = list
        .iter()
        .take(20)
        .map(|b| EtlSummaryRow {
            key: b.key.clone(),
            count: b.count,
            sum: (b.sum * 100.0).round() / 100.0,
            avg: ((b.sum / b.count as f64) * 100.0).round() / 100.0,
            min: b.min,
            max: b.max,
        })
        .collect();
    let report = serde_json::to_string(&top).unwrap();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let top0_sum = list.first().map(|b| b.sum.round() as i64).unwrap_or(0);
    let errors = if list.len() == 80 && kept == 949927 && report.len() > 500 { 0 } else { 1 };
    println!(
        "{{\"bench\":\"etl_agg\",\"ops\":{},\"errors\":{},\"elapsed_ms\":{:.2},\"ops_per_sec\":{:.2},\"kept\":{},\"top0_sum\":{}}}",
        rows, errors, elapsed_ms, rows as f64 * 1000.0 / elapsed_ms, kept, top0_sum
    );
}


fn main() {
    bench_etl_agg();
}
