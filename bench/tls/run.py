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

PROBE_RE = re.compile(
    r"RSS_KB=(\d+)\s+USER_MS=([0-9.]+)\s+SYS_MS=([0-9.]+)"
    r"(?:\s+WALL_MS=([0-9.]+)\s+MINFLT=(\d+)\s+MAJFLT=(\d+)\s+VCSW=(\d+)\s+IVCSW=(\d+))?"
)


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


def parse_probe(err: str):
    m = PROBE_RE.search(err)
    if not m:
        raise RuntimeError(f"Could not parse rss_probe metrics from: {err}")
    return {
        "rss_kb": int(m.group(1)),
        "user_ms": float(m.group(2)),
        "sys_ms": float(m.group(3)),
        "wall_ms": float(m.group(4)) if m.group(4) is not None else 0.0,
        "minflt": int(m.group(5)) if m.group(5) is not None else 0,
        "majflt": int(m.group(6)) if m.group(6) is not None else 0,
        "vcsw": int(m.group(7)) if m.group(7) is not None else 0,
        "ivcsw": int(m.group(8)) if m.group(8) is not None else 0,
    }


def run_one_probed(binary: Path, bench: str):
    out, err = run_cmd([str(RSS_PROBE), str(binary), str(CERTS_DIR), bench])
    probe = parse_probe(err)
    data = None
    for line in out.strip().splitlines():
        if line.startswith("{"):
            data = json.loads(line)
            break
    if data is None:
        raise RuntimeError(f"No JSON output from {binary} {bench}: {out}")
    data.update(probe)
    return data


def summarize_samples(samples):
    val = statistics.median(s["value"] for s in samples)
    avg_us = statistics.median(s["avg_us"] for s in samples)
    p50_us = statistics.median(s["p50_us"] for s in samples)
    p95_us = statistics.median(s["p95_us"] for s in samples)
    p99_us = statistics.median(s["p99_us"] for s in samples)
    rss_mib = statistics.median(s["rss_kb"] for s in samples) / 1024.0
    user_ms = statistics.median(s["user_ms"] for s in samples)
    sys_ms = statistics.median(s["sys_ms"] for s in samples)
    cpu_ms = user_ms + sys_ms
    wall_ms = statistics.median(s["wall_ms"] for s in samples)
    elapsed_ms = statistics.median(s["elapsed_ms"] for s in samples)
    iters = samples[0]["iters"]
    cpu_pct = (cpu_ms / wall_ms * 100.0) if wall_ms > 0 else 0.0
    cpu_us_op = (cpu_ms * 1000.0 / iters) if iters > 0 else 0.0
    minflt = int(statistics.median(s["minflt"] for s in samples))
    ivcsw = int(statistics.median(s["ivcsw"] for s in samples))
    return {
        "value": val,
        "unit": samples[0]["unit"],
        "elapsed_ms": elapsed_ms,
        "iters": iters,
        "avg_us": avg_us,
        "p50_us": p50_us,
        "p95_us": p95_us,
        "p99_us": p99_us,
        "rss_mib": round(rss_mib, 2),
        "user_ms": round(user_ms, 2),
        "sys_ms": round(sys_ms, 2),
        "cpu_ms": round(cpu_ms, 2),
        "cpu_pct": round(cpu_pct, 1),
        "cpu_us_op": round(cpu_us_op, 3),
        "minflt": minflt,
        "ivcsw": ivcsw,
    }


def bench_memory(runs: int):
    jolt_kib, ossl_kib = [], []
    jolt_rss, ossl_rss = [], []
    jolt_cpu, ossl_cpu = [], []
    jolt_flt, ossl_flt = [], []
    for _ in range(runs):
        order = ["jolt", "openssl"]
        random.shuffle(order)
        for which in order:
            b = JOLT_BIN if which == "jolt" else OSSL_BIN
            base = run_one_probed(b, "mem_base")
            full = run_one_probed(b, "mem_1000")
            kib_per_conn = max(0.0, (full["rss_kb"] - base["rss_kb"]) / 1000.0)
            cpu_ms = (full["user_ms"] + full["sys_ms"]) - (base["user_ms"] + base["sys_ms"])
            if which == "jolt":
                jolt_kib.append(kib_per_conn)
                jolt_rss.append(full["rss_kb"] / 1024.0)
                jolt_cpu.append(max(0.0, cpu_ms))
                jolt_flt.append(max(0, full["minflt"] - base["minflt"]))
            else:
                ossl_kib.append(kib_per_conn)
                ossl_rss.append(full["rss_kb"] / 1024.0)
                ossl_cpu.append(max(0.0, cpu_ms))
                ossl_flt.append(max(0, full["minflt"] - base["minflt"]))
    return {
        "jolt": {
            "kib_per_conn": round(statistics.median(jolt_kib), 2),
            "peak_rss_mib": round(statistics.median(jolt_rss), 2),
            "cpu_ms_1000": round(statistics.median(jolt_cpu), 1),
            "minflt_delta": int(statistics.median(jolt_flt)),
        },
        "openssl": {
            "kib_per_conn": round(statistics.median(ossl_kib), 2),
            "peak_rss_mib": round(statistics.median(ossl_rss), 2),
            "cpu_ms_1000": round(statistics.median(ossl_cpu), 1),
            "minflt_delta": int(statistics.median(ossl_flt)),
        },
    }


def measure_footprint():
    def linked_crypto_libs(binary: Path):
        out, _ = run_cmd(["ldd", str(binary)])
        libs = {}
        for line in out.splitlines():
            m = re.search(r"(lib(?:ssl|crypto)\.so\S*)\s*=>\s*(\S+)", line)
            if m:
                p = Path(m.group(2)).resolve()
                if p.exists():
                    libs[m.group(1)] = p.stat().st_size
        return libs

    j_bin = JOLT_BIN.stat().st_size
    o_bin = OSSL_BIN.stat().st_size
    j_libs = linked_crypto_libs(JOLT_BIN)
    o_libs = linked_crypto_libs(OSSL_BIN)
    return {
        "jolt": {
            "binary_kb": round(j_bin / 1024.0, 1),
            "crypto_libs_kb": round(sum(j_libs.values()) / 1024.0, 1),
            "total_kb": round((j_bin + sum(j_libs.values())) / 1024.0, 1),
            "libs": {k: round(v / 1024.0, 1) for k, v in j_libs.items()},
        },
        "openssl": {
            "binary_kb": round(o_bin / 1024.0, 1),
            "crypto_libs_kb": round(sum(o_libs.values()) / 1024.0, 1),
            "total_kb": round((o_bin + sum(o_libs.values())) / 1024.0, 1),
            "libs": {k: round(v / 1024.0, 1) for k, v in o_libs.items()},
        },
    }


def fmt_num(v: float) -> str:
    if v >= 1000:
        return f"{v:,.1f}"
    if v >= 10:
        return f"{v:.1f}"
    return f"{v:.2f}"


def fmt_lat(us: float) -> str:
    if us < 1.0:
        return f"{us * 1000.0:.0f}ns"
    if us < 1000.0:
        return f"{us:.1f}us"
    return f"{us / 1000.0:.2f}ms"


HUGE_SECTIONS = [
    (
        "Huge Streaming — 1 GiB TLS 1.3 & 2 GiB Hashing (flat RAM check)",
        [
            "tls_stream_1g",
            "sha256_stream_2g",
            "sha512_stream_2g",
        ],
    ),
    (
        "Huge Single-Buffer — 1 GiB One-Shot (64-bit counter & digest match check)",
        [
            "sha256_1g",
            "sha512_1g",
            "aes128_gcm_1g",
            "aes256_gcm_1g",
            "chacha20_1g",
        ],
    ),
]


def main():
    ap = argparse.ArgumentParser(
        description="Jolt vs OpenSSL TLS & crypto benchmark (throughput, latency, CPU, RAM, footprint)"
    )
    ap.add_argument("--runs", type=int, default=3, help="Paired randomized trials per benchmark (median)")
    ap.add_argument("--filter", type=str, default="", help="Substring filter for benchmark names")
    ap.add_argument("--no-build", action="store_true", help="Skip rebuilding binaries")
    ap.add_argument("--skip-mem", action="store_true", help="Skip memory-per-connection probe")
    ap.add_argument("--huge", action="store_true", help="Also run 1 GiB single-buffer & 1-2 GiB streaming workloads")
    ap.add_argument("--only-huge", action="store_true", help="Run only the 1-2 GiB huge workloads")
    ap.add_argument("--save", type=str, default="", help="Save JSON results to file")
    args = ap.parse_args()

    if not args.no_build:
        build_all()

    ossl_ver, _ = run_cmd(["openssl", "version"])
    print(
        f"\nComparing Jolt (pure-Jolt crypto/TLS) vs {ossl_ver.strip()} "
        f"({args.runs}-run paired randomized median, probed via wait4/rusage)\n"
    )

    active_sections = HUGE_SECTIONS if args.only_huge else (SECTIONS + HUGE_SECTIONS if args.huge else SECTIONS)

    results = {}
    all_pcts = []
    j_rss_all, o_rss_all = [], []
    j_cpu_pct_all, o_cpu_pct_all = [], []
    p99_ratios = []
    digest_checked = 0
    digest_mismatches = []

    hdr = (
        f"{'Benchmark':<21} {'Unit':<6} {'Jolt':>10} {'OpenSSL':>10} {'J/O':>7} "
        f"{'p50 (J/O)':>18} {'p99 (J/O)':>18} {'CPU/op (J/O)':>18} {'RSS MiB (J/O)':>15}"
    )

    for title, names in active_sections:
        selected = [n for n in names if not args.filter or args.filter in n]
        if not selected:
            continue
        print(f"=== {title} ===")
        print(hdr)
        print("-" * len(hdr))
        for name in selected:
            j_samples = []
            o_samples = []
            o_skipped = False
            for _ in range(args.runs):
                order = ["jolt", "openssl"]
                random.shuffle(order)
                for which in order:
                    if which == "jolt":
                        j_samples.append(run_one_probed(JOLT_BIN, name))
                    else:
                        r = run_one_probed(OSSL_BIN, name)
                        if r.get("skipped"):
                            o_skipped = True
                        else:
                            o_samples.append(r)

            jm = summarize_samples(j_samples)
            j_dig = j_samples[0].get("digest", "")
            if j_dig:
                jm["digest"] = j_dig
            if o_skipped or not o_samples:
                results[name] = {"jolt": jm, "openssl": None}
                p50_s = f"{fmt_lat(jm['p50_us'])}/n/a"
                p99_s = f"{fmt_lat(jm['p99_us'])}/n/a"
                cpu_s = f"{fmt_lat(jm['cpu_us_op'])}/n/a"
                rss_s = f"{jm['rss_mib']:.1f}/n/a"
                print(
                    f"{name:<21} {jm['unit']:<6} {fmt_num(jm['value']):>10} {'n/a':>10} {'n/a':>7} "
                    f"{p50_s:>18} {p99_s:>18} {cpu_s:>18} {rss_s:>15}"
                )
            else:
                om = summarize_samples(o_samples)
                o_dig = o_samples[0].get("digest", "")
                if o_dig:
                    om["digest"] = o_dig
                if j_dig and o_dig:
                    digest_checked += 1
                    if j_dig != o_dig:
                        digest_mismatches.append((name, j_dig, o_dig))
                pct = (jm["value"] / om["value"] * 100.0) if om["value"] > 0 else 0.0
                results[name] = {"jolt": jm, "openssl": om, "pct": round(pct, 1)}
                all_pcts.append(pct)
                j_rss_all.append(jm["rss_mib"])
                o_rss_all.append(om["rss_mib"])
                j_cpu_pct_all.append(jm["cpu_pct"])
                o_cpu_pct_all.append(om["cpu_pct"])
                if jm["p99_us"] > 0 and om["p99_us"] > 0:
                    p99_ratios.append(om["p99_us"] / jm["p99_us"])

                p50_s = f"{fmt_lat(jm['p50_us'])}/{fmt_lat(om['p50_us'])}"
                p99_s = f"{fmt_lat(jm['p99_us'])}/{fmt_lat(om['p99_us'])}"
                cpu_s = f"{fmt_lat(jm['cpu_us_op'])}/{fmt_lat(om['cpu_us_op'])}"
                rss_s = f"{jm['rss_mib']:.1f}/{om['rss_mib']:.1f}"
                print(
                    f"{name:<21} {jm['unit']:<6} {fmt_num(jm['value']):>10} {fmt_num(om['value']):>10} "
                    f"{pct:>6.1f}% {p50_s:>18} {p99_s:>18} {cpu_s:>18} {rss_s:>15}"
                )
        print()

    if not args.only_huge and not args.skip_mem and (not args.filter or "mem" in args.filter):
        print("=== TLS 1.3 Resource Usage: 1,000 Live Connections (lower is better) ===")
        mem = bench_memory(args.runs)
        jm, om = mem["jolt"], mem["openssl"]
        results["mem_1000_conns"] = mem
        kib_ratio = (om["kib_per_conn"] / jm["kib_per_conn"]) if jm["kib_per_conn"] > 0 else 0.0
        print(f"{'Metric':<26} {'Unit':<10} {'Jolt':>12} {'OpenSSL':>12} {'OSSL / Jolt':>12}")
        print("-" * 76)
        print(
            f"{'RAM per connection':<26} {'KiB/conn':<10} {jm['kib_per_conn']:>12.2f} "
            f"{om['kib_per_conn']:>12.2f} {kib_ratio:>11.2f}x"
        )
        rss_ratio = (om["peak_rss_mib"] / jm["peak_rss_mib"]) if jm["peak_rss_mib"] > 0 else 0.0
        print(
            f"{'Peak RSS (1,000 conns)':<26} {'MiB':<10} {jm['peak_rss_mib']:>12.2f} "
            f"{om['peak_rss_mib']:>12.2f} {rss_ratio:>11.2f}x"
        )
        cpu_ratio = (om["cpu_ms_1000"] / jm["cpu_ms_1000"]) if jm["cpu_ms_1000"] > 0 else 0.0
        print(
            f"{'CPU time (500 handshakes)':<26} {'ms':<10} {jm['cpu_ms_1000']:>12.1f} "
            f"{om['cpu_ms_1000']:>12.1f} {cpu_ratio:>11.2f}x"
        )
        flt_ratio = (om["minflt_delta"] / jm["minflt_delta"]) if jm["minflt_delta"] > 0 else 0.0
        print(
            f"{'Minor page faults delta':<26} {'faults':<10} {jm['minflt_delta']:>12,d} "
            f"{om['minflt_delta']:>12,d} {flt_ratio:>11.2f}x"
        )
        print()

    if not args.only_huge and (not args.filter or "size" in args.filter or "footprint" in args.filter):
        print("=== Binary & Shared Library Footprint (lower is better) ===")
        fp = measure_footprint()
        results["footprint"] = fp
        jf, of = fp["jolt"], fp["openssl"]
        tot_ratio = (of["total_kb"] / jf["total_kb"]) if jf["total_kb"] > 0 else 0.0
        print(f"{'Artifact':<26} {'Unit':<10} {'Jolt':>12} {'OpenSSL':>12} {'OSSL / Jolt':>12}")
        print("-" * 76)
        print(f"{'Benchmark binary':<26} {'KiB':<10} {jf['binary_kb']:>12.1f} {of['binary_kb']:>12.1f} {'':>12}")
        print(
            f"{'Linked libssl + libcrypto':<26} {'KiB':<10} {jf['crypto_libs_kb']:>12.1f} "
            f"{of['crypto_libs_kb']:>12.1f} {'':>12}"
        )
        print(
            f"{'Total crypto/TLS deploy':<26} {'KiB':<10} {jf['total_kb']:>12.1f} "
            f"{of['total_kb']:>12.1f} {tot_ratio:>11.2f}x"
        )
        print()

    if all_pcts:
        print("=== Overall Resource Summary (across matched benchmarks) ===")
        print(f"  Throughput Jolt / OpenSSL : median {statistics.median(all_pcts):.1f}%  (min {min(all_pcts):.1f}%, max {max(all_pcts):.1f}%)")
        print(f"  Peak RSS across workloads : Jolt median {statistics.median(j_rss_all):.1f} MiB vs OpenSSL {statistics.median(o_rss_all):.1f} MiB")
        print(f"  CPU utilization (single)  : Jolt median {statistics.median(j_cpu_pct_all):.1f}% vs OpenSSL {statistics.median(o_cpu_pct_all):.1f}%")
        if p99_ratios:
            print(f"  Tail latency (p99 O/J)    : median {statistics.median(p99_ratios):.2f}x (>1.0x = Jolt lower p99)")
        if digest_checked > 0:
            if not digest_mismatches:
                print(f"  1-2 GiB digest/tag verify : PASS ({digest_checked}/{digest_checked} byte-for-byte identical to OpenSSL)")
            else:
                print(f"  1-2 GiB digest/tag verify : FAIL ({len(digest_mismatches)} mismatches!)")
                for bname, jd, od in digest_mismatches:
                    print(f"    MISMATCH {bname}: jolt={jd} openssl={od}")
        print()

    if args.save:
        Path(args.save).write_text(json.dumps(results, indent=2) + "\n")
        print(f"Saved results to {args.save}")

    if digest_mismatches:
        sys.exit(1)


if __name__ == "__main__":
    main()
