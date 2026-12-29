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
