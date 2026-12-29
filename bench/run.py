#!/usr/bin/env python3
"""Build and run the Jolt benchmark suite across Jolt, C, Rust, and Go."""

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
REPO_ROOT = BENCH_DIR.parent
BIN_DIR = BENCH_DIR / "bin"

TIERS = {
    "simple": [
        "http1", "http2", "ws", "sse", "udp", "gzip",
        "crypto", "json", "map", "regex", "concurrency", "io",
    ],
    "advanced": [
        "etl_agg", "text_index", "api_service", "graph_algo", "cpu_compute", "soa_sim",
    ],
    "stress": [
        "http_storm", "ws_fanout", "pipeline", "mem_churn", "arena_burst",
    ],
}

C_LINK_FLAGS = {
    "http1": ["-lpthread", "-lm"],
    "http2": ["-lnghttp2", "-lpthread", "-lm"],
    "ws": ["-lwebsockets", "-lpthread", "-lm"],
    "sse": ["-lpthread", "-lm"],
    "udp": ["-lpthread", "-lm"],
    "gzip": ["-lz", "-lm"],
    "crypto": ["-lcrypto", "-lm"],
    "json": ["-lcjson", "-lm"],
    "map": ["-lm"],
    "regex": ["-lpcre2-8", "-lm"],
    "concurrency": ["-lpthread", "-lm"],
    "io": ["-lm"],
    "etl_agg": ["-lcjson", "-lm"],
    "text_index": ["-lpcre2-8", "-lm"],
    "api_service": ["-lcjson", "-lz", "-lcrypto", "-lpthread", "-lm"],
    "graph_algo": ["-lm"],
    "cpu_compute": ["-lm"],
    "soa_sim": ["-lm"],
    "http_storm": ["-lpthread", "-lm"],
    "ws_fanout": ["-lpthread", "-lm"],
    "pipeline": ["-lpthread", "-lm"],
    "mem_churn": ["-lm"],
    "arena_burst": ["-lm"],
}

LATENCY_WORKLOADS = {
    "http1", "http2", "ws", "sse", "udp",
    "api_service", "http_storm", "ws_fanout",
}

HIGHER_IS_BETTER = {
    "http1", "http2", "ws", "sse", "udp", "gzip", "io",
    "api_service", "http_storm", "ws_fanout",
}

MB_S_WORKLOADS = {"gzip", "json", "io"}

LANG_LABELS = {
    "jolt": "Jolt",
    "c": "C (gcc -O3)",
    "rust": "Rust",
    "go": "Go",
}


def find_jolt():
    env_jolt = os.environ.get("JOLT")
    if env_jolt:
        return env_jolt
    local = REPO_ROOT / "build" / "jolt"
    if local.exists():
        return str(local)
    which = shutil.which("jolt")
    if which:
        return which
    raise RuntimeError("jolt binary not found (run `make compiler` or set JOLT=/path/to/jolt)")


def jolt_env():
    env = os.environ.copy()
    local_jolt = REPO_ROOT / "build" / "jolt"
    if Path(find_jolt()).resolve() == local_jolt.resolve():
        env.setdefault("JOLT_STD_DIR", str(REPO_ROOT / "lib" / "std"))
        core_lib = REPO_ROOT / "build" / "libjolt_core.a"
        if core_lib.exists():
            env.setdefault("JOLT_RUNTIME_LIB", str(core_lib))
    return env


def ensure_probe():
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    probe = BIN_DIR / "rss_probe"
    src = BENCH_DIR / "rss_probe.c"
    if not probe.exists() or probe.stat().st_mtime < src.stat().st_mtime:
        subprocess.run(["gcc", "-O2", str(src), "-o", str(probe)], check=True)
    return probe


def bin_path(lang, tier, wl):
    if lang == "rust":
        return BENCH_DIR / "target" / "release" / f"{tier}_{wl}"
    return BIN_DIR / f"{lang}_{tier}_{wl}"


def build_one(lang, tier, wl):
    src = BENCH_DIR / tier / wl / f"{wl}.{ {'jolt': 'jt', 'c': 'c', 'go': 'go', 'rust': 'rs'}[lang] }"
    out = bin_path(lang, tier, wl)
    if lang == "jolt":
        cmd = [find_jolt(), "build", "--release", str(src), "-o", str(out)]
        p = subprocess.run(cmd, env=jolt_env(), capture_output=True, text=True)
    elif lang == "c":
        cmd = ["gcc", "-O3", str(src), "-o", str(out)] + C_LINK_FLAGS[wl]
        p = subprocess.run(cmd, capture_output=True, text=True)
    elif lang == "go":
        cmd = ["go", "build", "-o", str(out), f"{tier}/{wl}/{wl}.go"]
        p = subprocess.run(cmd, cwd=BENCH_DIR, capture_output=True, text=True)
    else:
        return (lang, tier, wl, True, "")
    if p.returncode != 0:
        return (lang, tier, wl, False, (p.stderr or p.stdout).strip())
    return (lang, tier, wl, True, "")


def build_selected(selected, langs, jobs):
    BIN_DIR.mkdir(parents=True, exist_ok=True)
    ensure_probe()
    failures = []

    if "rust" in langs:
        cmd = ["cargo", "build", "--release"]
        for tier, wl in selected:
            cmd.extend(["--bin", f"{tier}_{wl}"])
        print(f"Building {len(selected)} Rust binaries...", flush=True)
        p = subprocess.run(cmd, cwd=BENCH_DIR, capture_output=True, text=True)
        if p.returncode != 0:
            failures.append(("rust", "all", "cargo", (p.stderr or p.stdout).strip()))

    tasks = [(lang, tier, wl) for tier, wl in selected for lang in langs if lang != "rust"]
    if tasks:
        print(f"Building {len(tasks)} Jolt/C/Go binaries (jobs={jobs})...", flush=True)
        with ThreadPoolExecutor(max_workers=jobs) as pool:
            for lang, tier, wl, ok, err in pool.map(lambda t: build_one(*t), tasks):
                if not ok:
                    failures.append((lang, tier, wl, err))

    if failures:
        for lang, tier, wl, err in failures:
            print(f"[BUILD FAIL] {lang} {tier}/{wl}:\n{err}\n", file=sys.stderr)
        sys.exit(1)
    print(f"All {len(selected) * len(langs)} binaries built cleanly.", flush=True)


def run_measured(probe, cmd, timeout=90):
    t0 = time.perf_counter()
    p = subprocess.Popen([str(probe)] + cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        out, err = p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        p.kill()
        p.communicate()
        return {
            "exit_code": -9,
            "wall_ms": round((time.perf_counter() - t0) * 1000.0, 2),
            "user_ms": 0.0,
            "sys_ms": 0.0,
            "cpu_ms": 0.0,
            "cpu_pct": 0.0,
            "rss_mb": 0.0,
            "data": None,
            "stderr": "TIMEOUT",
        }
    wall_ms = (time.perf_counter() - t0) * 1000.0
    rss_kb = user_ms = sys_ms = 0.0
    clean_err = []
    for line in err.splitlines():
        if line.startswith("RSS_KB="):
            parts = dict(kv.split("=", 1) for kv in line.strip().split())
            rss_kb = float(parts.get("RSS_KB", 0.0))
            user_ms = float(parts.get("USER_MS", 0.0))
            sys_ms = float(parts.get("SYS_MS", 0.0))
        else:
            clean_err.append(line)
    cpu_ms = user_ms + sys_ms
    data = None
    for line in out.strip().splitlines():
        line = line.strip()
        if line.startswith("{") and line.endswith("}"):
            try:
                data = json.loads(line)
                break
            except Exception:
                pass
    return {
        "exit_code": p.returncode,
        "wall_ms": round(wall_ms, 2),
        "user_ms": round(user_ms, 2),
        "sys_ms": round(sys_ms, 2),
        "cpu_ms": round(cpu_ms, 2),
        "cpu_pct": round((cpu_ms / wall_ms * 100.0) if wall_ms > 0 else 0.0, 1),
        "rss_mb": round(rss_kb / 1024.0, 2),
        "data": data,
        "stderr": "\n".join(clean_err)[:200],
    }


def is_clean(r):
    if r["exit_code"] != 0 or r["data"] is None:
        return False
    return int(r["data"].get("errors", 0)) == 0 and int(r["data"].get("dropped", 0)) == 0


def summarize(tier, wl, runs):
    clean = [r for r in runs if is_clean(r)]
    parsed = [r for r in runs if r["exit_code"] == 0 and r["data"] is not None]
    if clean:
        pool = clean
        valid = True
        reason = ""
    elif parsed:
        pool = parsed
        valid = False
        d = pool[len(pool) // 2]["data"]
        reason = f"err={d.get('errors', 0)} dropped={d.get('dropped', 0)}"
    else:
        r0 = runs[0]
        return {
            "tier": tier,
            "valid": False,
            "fail_reason": r0["stderr"] or f"exit={r0['exit_code']}",
            "elapsed_ms": round(statistics.median([r["wall_ms"] for r in runs]), 2),
            "rss_mb": round(statistics.median([r["rss_mb"] for r in runs]), 2),
            "cpu_pct": round(statistics.median([r["cpu_pct"] for r in runs]), 1),
            "ops_per_sec": 0.0,
            "errors": -1,
        }
    pool.sort(key=lambda r: r["data"].get("elapsed_ms", r["wall_ms"]))
    med = pool[len(pool) // 2]
    data = dict(med["data"])
    data.setdefault("errors", 0)
    data.setdefault("dropped", 0)
    return {
        "tier": tier,
        "valid": valid,
        "fail_reason": reason,
        "wall_ms": round(statistics.median([r["wall_ms"] for r in pool]), 2),
        "user_ms": round(statistics.median([r["user_ms"] for r in pool]), 1),
        "sys_ms": round(statistics.median([r["sys_ms"] for r in pool]), 1),
        "rss_mb": round(statistics.median([r["rss_mb"] for r in pool]), 2),
        "cpu_pct": round(statistics.median([r["cpu_pct"] for r in pool]), 1),
        **data,
    }


def rank(wl, entries):
    good = [(k, v) for k, v in entries.items() if v.get("valid")]
    bad = [(k, v) for k, v in entries.items() if not v.get("valid")]
    if wl in HIGHER_IS_BETTER:
        good.sort(key=lambda kv: (-float(kv[1].get("ops_per_sec", 0.0)), float(kv[1].get("elapsed_ms", 1e18))))
    else:
        good.sort(key=lambda kv: (float(kv[1].get("elapsed_ms", 1e18)), float(kv[1].get("rss_mb", 1e18))))
    out = [(f"#{i}", k, v) for i, (k, v) in enumerate(good, 1)]
    out.extend(("FAIL", k, v) for k, v in bad)
    return out


def fmt_metric(wl, e):
    if not e.get("valid"):
        return f"FAIL ({e.get('fail_reason', '')})"
    if wl == "crypto":
        return f"SHA {e['sha256_mb_s']:.1f} MB/s | HMAC {e['hmac_ops_s']:,.0f}/s | UUID {e['uuid_ops_s']:,.0f}/s"
    if wl in MB_S_WORKLOADS:
        return f"{e['ops_per_sec']:.1f} MB/s"
    return f"{e['ops_per_sec']:,.1f} ops/s"


def main():
    ap = argparse.ArgumentParser(description="Build and run Jolt benchmarks")
    ap.add_argument("--tier", choices=["simple", "advanced", "stress"], action="append")
    ap.add_argument("--workload", help="Comma-separated workload names")
    ap.add_argument("--lang", default="jolt,c,rust,go", help="Comma-separated languages (jolt,c,rust,go)")
    ap.add_argument("--runs", type=int, default=3, help="Measured runs per binary (median reported)")
    ap.add_argument("--jobs", type=int, default=min(os.cpu_count() or 4, 8), help="Parallel build jobs")
    ap.add_argument("--build-only", action="store_true", help="Compile binaries without running them")
    ap.add_argument("--skip-build", action="store_true", help="Run existing binaries without rebuilding")
    ap.add_argument("--json", help="Write full results JSON to this path")
    args = ap.parse_args()

    tiers = args.tier or ["simple", "advanced", "stress"]
    langs = [x.strip() for x in args.lang.split(",") if x.strip()]
    wanted = {x.strip() for x in args.workload.split(",") if x.strip()} if args.workload else None

    selected = []
    for t in tiers:
        for wl in TIERS[t]:
            if wanted is None or wl in wanted:
                selected.append((t, wl))
    if not selected:
        print("No matching workloads.", file=sys.stderr)
        sys.exit(2)

    if not args.skip_build:
        build_selected(selected, langs, args.jobs)
    if args.build_only:
        return

    probe = ensure_probe()
    results = {}
    for tier, wl in selected:
        print(f"\n=== {tier}/{wl} ===", flush=True)
        entries = {}
        for lang in langs:
            exe = bin_path(lang, tier, wl)
            run_list = [run_measured(probe, [str(exe)]) for _ in range(args.runs)]
            entries[LANG_LABELS[lang]] = summarize(tier, wl, run_list)
        results[f"{tier}/{wl}"] = entries
        for pos, label, e in rank(wl, entries):
            lat = ""
            if wl in LATENCY_WORKLOADS and wl != "sse" and e.get("valid"):
                lat = f"  p50/p95/p99={e.get('p50_us', 0):.1f}/{e.get('p95_us', 0):.1f}/{e.get('p99_us', 0):.1f}us"
            print(
                f"  {pos:<4} {label:<14} {fmt_metric(wl, e):<36} "
                f"{e.get('elapsed_ms', 0):>8.2f} ms  RSS {e.get('rss_mb', 0):>6.2f} MB  "
                f"CPU {e.get('cpu_pct', 0):>5.1f}%{lat}"
            )

    if args.json:
        Path(args.json).write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
        print(f"\nWrote {args.json}")


if __name__ == "__main__":
    main()
