#!/usr/bin/env python3
import argparse
import json
import os
import random
import re
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TLS_DIR = ROOT / "bench" / "tls"
CERTS_DIR = TLS_DIR / "certs"
BIN_DIR = ROOT / "bench" / "bin"
JOLT_BIN = BIN_DIR / "tls_bench_jolt"
OSSL_BIN = BIN_DIR / "tls_bench_openssl"
RSS_PROBE = BIN_DIR / "rss_probe"

SECTIONS = [
    (
        "TLS 1.3 Bulk Transfer (in-memory, TLS_AES_128_GCM_SHA256)",
        [
            "tls_send_16k",
            "tls_recv_16k",
            "tls_roundtrip_1m",
            "tls_small_64b",
        ],
    ),
    (
        "TLS 1.3 Handshakes (in-memory client+server, X25519)",
        [
            "hs_full_ecdsa_p256",
            "hs_full_ed25519",
            "hs_full_rsa2048",
            "hs_resumed_psk",
            "hs_full_pqc_mlkem768",
        ],
    ),
    (
        "Hashing — Small / Record / Medium / Huge (MiB/s)",
        [
            "sha256_64b",
            "sha256_16k",
            "sha256_1m",
            "sha256_64m",
            "sha512_64b",
            "sha512_16k",
            "sha512_1m",
            "sha512_64m",
        ],
    ),
    (
        "AEAD — Small / Record / Medium / Huge (MiB/s)",
        [
            "aes128_gcm_64b",
            "aes128_gcm_16k",
            "aes128_gcm_1m",
            "aes128_gcm_64m",
            "aes256_gcm_64b",
            "aes256_gcm_16k",
            "aes256_gcm_1m",
            "aes256_gcm_64m",
            "chacha20_64b",
            "chacha20_16k",
            "chacha20_1m",
            "chacha20_64m",
        ],
    ),
    (
        "Asymmetric Primitives (ops/s)",
        [
            "x25519_dh",
            "ed25519_sign",
            "ed25519_verify",
            "p256_sign",
            "p256_verify",
            "rsa2048_sign",
            "rsa2048_verify",
        ],
    ),
]


def run_cmd(cmd, cwd=ROOT):
    proc = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    if proc.returncode != 0:
        sys.stderr.write(f"Command failed: {' '.join(map(str, cmd))}\n")
        sys.stderr.write(proc.stdout)
        sys.stderr.write(proc.stderr)
        sys.exit(proc.returncode)
    return proc.stdout, proc.stderr


def build_all():
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    jolt = ROOT / "build" / "jolt"
    if not jolt.exists():
        jolt = Path("jolt")
    print("Building rss_probe, tls_bench_openssl, and tls_bench_jolt...", flush=True)
    run_cmd(["gcc", "-O2", str(ROOT / "bench" / "rss_probe.c"), "-o", str(RSS_PROBE)])
    run_cmd(
        [
            "gcc",
            "-O3",
            "-Wall",
            "-Wextra",
            str(TLS_DIR / "tls_bench_openssl.c"),
            "-o",
            str(OSSL_BIN),
            "-lssl",
            "-lcrypto",
        ]
    )
    run_cmd([str(jolt), "build", "--release", str(TLS_DIR / "tls_bench.jt"), "-o", str(JOLT_BIN)])


def run_one(binary: Path, bench: str):
    out, _ = run_cmd([str(binary), str(CERTS_DIR), bench])
    for line in out.strip().splitlines():
        if line.startswith("{"):
            return json.loads(line)
    raise RuntimeError(f"No JSON output from {binary} {bench}: {out}")


def measure_rss_kb(binary: Path, mode: str) -> int:
    _, err = run_cmd([str(RSS_PROBE), str(binary), str(CERTS_DIR), mode])
    m = re.search(r"RSS_KB=(\d+)", err)
    if not m:
        raise RuntimeError(f"Could not parse RSS_KB from {err}")
    return int(m.group(1))


def bench_memory(runs: int):
    jolt_vals = []
    ossl_vals = []
    for _ in range(runs):
        order = ["jolt", "openssl"]
        random.shuffle(order)
        for which in order:
            b = JOLT_BIN if which == "jolt" else OSSL_BIN
            base = measure_rss_kb(b, "mem_base")
            full = measure_rss_kb(b, "mem_1000")
            kib_per_conn = max(0.0, (full - base) / 1000.0)
            if which == "jolt":
                jolt_vals.append(kib_per_conn)
            else:
                ossl_vals.append(kib_per_conn)
    return statistics.median(jolt_vals), statistics.median(ossl_vals)


def fmt_num(v: float) -> str:
    if v >= 1000:
        return f"{v:,.1f}"
    if v >= 10:
        return f"{v:.1f}"
    return f"{v:.2f}"


def main():
    ap = argparse.ArgumentParser(description="rustls-style Jolt vs OpenSSL TLS & crypto benchmark")
    ap.add_argument("--runs", type=int, default=3, help="Paired randomized trials per benchmark (median)")
    ap.add_argument("--filter", type=str, default="", help="Substring filter for benchmark names")
    ap.add_argument("--no-build", action="store_true", help="Skip rebuilding binaries")
    ap.add_argument("--skip-mem", action="store_true", help="Skip memory-per-connection probe")
    ap.add_argument("--save", type=str, default="", help="Save JSON results to file")
    args = ap.parse_args()

    if not args.no_build:
        build_all()

    ossl_ver, _ = run_cmd(["openssl", "version"])
    print(f"\nComparing Jolt (pure-Jolt crypto/TLS) vs {ossl_ver.strip()} ({args.runs}-run paired randomized median)\n")

    results = {}

    for title, names in SECTIONS:
        selected = [n for n in names if not args.filter or args.filter in n]
        if not selected:
            continue
        print(f"=== {title} ===")
        print(f"{'Benchmark':<24} {'Unit':<8} {'Jolt':>12} {'OpenSSL':>12} {'Jolt / OSSL':>12}")
        print("-" * 72)
        for name in selected:
            j_samples = []
            o_samples = []
            unit = ""
            o_skipped = False
            for _ in range(args.runs):
                order = ["jolt", "openssl"]
                random.shuffle(order)
                for which in order:
                    if which == "jolt":
                        r = run_one(JOLT_BIN, name)
                        j_samples.append(r["value"])
                        unit = r["unit"]
                    else:
                        r = run_one(OSSL_BIN, name)
                        if r.get("skipped"):
                            o_skipped = True
                        else:
                            o_samples.append(r["value"])
            j_med = statistics.median(j_samples)
            if o_skipped or not o_samples:
                results[name] = {"unit": unit, "jolt": j_med, "openssl": None}
                print(f"{name:<24} {unit:<8} {fmt_num(j_med):>12} {'n/a':>12} {'n/a':>12}")
            else:
                o_med = statistics.median(o_samples)
                pct = (j_med / o_med * 100.0) if o_med > 0 else 0.0
                results[name] = {"unit": unit, "jolt": j_med, "openssl": o_med, "pct": pct}
                print(f"{name:<24} {unit:<8} {fmt_num(j_med):>12} {fmt_num(o_med):>12} {pct:>11.1f}%")
        print()

    if not args.skip_mem and (not args.filter or "mem" in args.filter):
        print("=== TLS 1.3 Memory per Live Connection (1,000 live conns, lower is better) ===")
        j_kib, o_kib = bench_memory(args.runs)
        ratio = (o_kib / j_kib) if j_kib > 0 else 0.0
        results["mem_per_conn"] = {"unit": "KiB/conn", "jolt": j_kib, "openssl": o_kib}
        print(f"{'Benchmark':<24} {'Unit':<8} {'Jolt':>12} {'OpenSSL':>12} {'OSSL / Jolt':>12}")
        print("-" * 72)
        print(f"{'mem_per_conn':<24} {'KiB/conn':<8} {fmt_num(j_kib):>12} {fmt_num(o_kib):>12} {ratio:>11.2f}x")
        print()

    if args.save:
        Path(args.save).write_text(json.dumps(results, indent=2) + "\n")
        print(f"Saved results to {args.save}")


if __name__ == "__main__":
    main()
