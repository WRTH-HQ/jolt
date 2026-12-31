# Benchmarks

Standalone benchmark suite comparing **Jolt**, **C (`gcc -O3`)**, **Rust**, and **Go** across 23 workloads grouped into three tiers.

## Layout

```text
bench/
  run.py                  # builds and runs workloads, prints ranked results
  rss_probe.c             # wait4 peak RSS and CPU time helper
  Cargo.toml              # shared Rust manifest (23 [[bin]] targets)
  go.mod                  # shared Go module
  simple/                 # 12 focused single-subsystem benchmarks
    http1/                #   http1.jt, http1.go, http1.rs, http1.c
    http2/
    ws/
    sse/
    udp/
    gzip/
    crypto/
    json/
    map/
    regex/
    concurrency/
    io/
  advanced/               # 6 multi-subsystem application benchmarks
    etl_agg/
    text_index/
    api_service/
    graph_algo/
    cpu_compute/
    soa_sim/
  stress/                 # 5 high-concurrency and memory-churn benchmarks
    http_storm/
    ws_fanout/
    pipeline/
    mem_churn/
    arena_burst/
  tls/                    # Jolt pure-crypto/TLS vs OpenSSL 3 benchmark suite
    run.py                # paired randomized runner (throughput, p50/p99, CPU, RSS, footprint)
    tls_bench.jt          # pure-Jolt TLS 1.3 + crypto harness
    tls_bench_openssl.c   # OpenSSL 3 TLS 1.3 + EVP harness
```

Each workload folder contains four standalone implementations (`<name>.jt`, `<name>.go`, `<name>.rs`, `<name>.c`) that run the same workload and print a single JSON line with throughput, elapsed time, error count, and latency percentiles (for network workloads).

## Prerequisites

- Jolt built locally (`make compiler`) or available on `PATH`
- `gcc`, `cargo`, and `go`
- C libraries used by the C implementations on Linux: `libnghttp2-dev`, `libwebsockets-dev`, `zlib1g-dev`, `libssl-dev`, `libcjson-dev`, `libpcre2-dev`

## Running

```bash
# Build and run all 23 workloads (3-run median)
python3 bench/run.py

# Run one tier
python3 bench/run.py --tier simple
python3 bench/run.py --tier advanced
python3 bench/run.py --tier stress

# Run specific workloads or languages
python3 bench/run.py --workload http1,json,cpu_compute --lang jolt,c,rust,go --runs 3

# Build every binary without running
python3 bench/run.py --build-only
```

## Pure-Jolt Crypto & TLS vs OpenSSL (`bench/tls/`)

Measures throughput (`MiB/s`, `ops/s`, `hs/s`), latency (`avg`, `p50`, `p95`, `p99`), CPU time per op, Peak RSS (per workload and `KiB/conn` across 1,000 live TLS 1.3 connections), page faults, and total binary + `libssl`/`libcrypto` footprint.

```bash
# Run the full 36-workload suite + 1,000-conn memory + footprint (3-run paired median)
python3 bench/tls/run.py --runs 3

# Include 1-2 GiB streaming and 1 GiB single-buffer workloads (verifies digests/tags byte-for-byte)
python3 bench/tls/run.py --huge --runs 3

# Run only the 1-2 GiB huge workloads
python3 bench/tls/run.py --only-huge --runs 3
```
