#!/usr/bin/env python3
"""Grammar-aware and mutation fuzzer for the Jolt compiler (check, fmt, lint, build)."""

from __future__ import annotations

import argparse
import os
import pathlib
import random
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_JOLT = ROOT / "build" / "jolt"

KEYWORDS = [
    "function", "const", "let", "mut", "type", "interface", "class", "enum",
    "return", "if", "else", "while", "for", "of", "match", "switch", "case",
    "async", "await", "spawn", "try", "catch", "unsafe", "export", "import",
    "true", "false", "null", "void", "i32", "i64", "u8", "u64", "usize",
    "f64", "number", "string", "boolean", "Result", "Ok", "Err", "Error",
    "Channel", "Promise", "Map", "Set", "Pointer", "Array",
]

OPS = ["+", "-", "*", "/", "%", "===", "!==", "<", "<=", ">", ">=", "&&", "||", "&", "|", "^", "<<", ">>", "??", "?", "!", "="]
DELIMS = ["(", ")", "{", "}", "[", "]", ";", ",", ":", ".", "=>", "<", ">"]


def is_crash(rc: int, stderr: str) -> bool:
    if rc < 0 or rc >= 128:
        return True
    low = stderr.lower()
    if "segmentation fault" in low or "assertion" in low or "panic:" in low or "bug[" in low:
        return True
    if "the code generator made wrong code" in low:
        return True
    return False


def collect_seeds() -> list[str]:
    seeds: list[str] = []
    for folder in (ROOT / "tests" / "programs", ROOT / "tests" / "syntax"):
        if not folder.exists():
            continue
        for p in sorted(folder.rglob("*.jt")):
            if "parts" in p.parts:
                continue
            try:
                text = p.read_text(encoding="utf-8")
                if len(text) <= 4000:
                    seeds.append(text)
            except OSError:
                pass
    return seeds


def mutate_source(rng: random.Random, src: str) -> str:
    lines = src.splitlines()
    if not lines:
        return src
    mode = rng.randrange(7)
    if mode == 0:
        idx = rng.randrange(len(lines))
        lines[idx] = lines[idx] + " " + rng.choice(KEYWORDS + OPS + DELIMS)
    elif mode == 1 and len(lines) > 1:
        del lines[rng.randrange(len(lines))]
    elif mode == 2:
        idx = rng.randrange(len(lines))
        lines.insert(idx, lines[idx])
    elif mode == 3:
        out = "\n".join(lines)
        pos = rng.randrange(max(1, len(out)))
        cut = min(len(out), pos + rng.randint(1, 12))
        return out[:pos] + rng.choice(["", "??", "<T>", "[]", "()", "{}", "=>", "/* ", "\"unterminated", "`${", "1e999999", "0xdeadbeef"]) + out[cut:]
    elif mode == 4:
        a = rng.randrange(len(lines))
        b = rng.randrange(len(lines))
        lines[a], lines[b] = lines[b], lines[a]
    elif mode == 5:
        out = "\n".join(lines)
        tok = rng.choice(["number", "string", "i32", "u8", "boolean", "null", "try", "catch", "const", "let"])
        rep = rng.choice(KEYWORDS)
        return out.replace(tok, rep, 1)
    else:
        idx = rng.randrange(len(lines))
        lines.insert(idx, f"const fuzz_{rng.randint(0, 99)} = {rng.choice(['null', '0', '[1, 2]', '{ a: 1 }', '(x: i32) => x + 1'])};")
    return "\n".join(lines) + "\n"


def gen_expr(rng: random.Random, depth: int = 0) -> str:
    if depth >= 2:
        return rng.choice(["0", "1", "42", "-7", "true", "false", '"hi"', "x", "y"])
    kind = rng.randrange(7)
    if kind == 0:
        return f"({gen_expr(rng, depth + 1)} {rng.choice(['+', '-', '*'])} {gen_expr(rng, depth + 1)})"
    if kind == 1:
        return f"({gen_expr(rng, depth + 1)} === {gen_expr(rng, depth + 1)})"
    if kind == 2:
        return f"[{gen_expr(rng, depth + 1)}, {gen_expr(rng, depth + 1)}]"
    if kind == 3:
        return f"{{ a: {gen_expr(rng, depth + 1)}, b: true }}"
    if kind == 4:
        return f"(x > 0 ? {gen_expr(rng, depth + 1)} : {gen_expr(rng, depth + 1)})"
    if kind == 5:
        return f"helper({rng.randint(0, 10)}, {rng.randint(0, 10)})"
    return rng.choice(["x", "y", "1", "2"])


def gen_valid_program(rng: random.Random) -> str:
    ret_ty = rng.choice(["i64", "number", "boolean"])
    if ret_ty == "i64":
        body_ret = f"return a + b + {rng.randint(-5, 20)};"
    elif ret_ty == "number":
        body_ret = f"return (a as number) + (b as number) * {rng.randint(1, 5)};"
    else:
        body_ret = "return a >= b;"

    parts = [
        f"type Pair = {{ first: i64; second: i64 }};",
        f"enum Tag {{ One, Two, Three }}",
        f"function helper(a: i64, b: i64): {ret_ty} {{",
        f"  {body_ret}",
        "}",
        "function main(): void {",
        f"  let x: i64 = {rng.randint(0, 20)};",
        f"  let y: i64 = {rng.randint(1, 20)};",
        "  const p: Pair = { first: x, second: y };",
        "  const items: i64[] = [p.first, p.second, x + y];",
        "  let acc: i64 = 0;",
        "  for (let i: usize = 0; i < (items.length as usize); i += 1) {",
        "    if (items[i] > 5) {",
        "      acc += items[i];",
        "    } else {",
        "      acc += 1;",
        "    }",
        "  }",
        "  const t = Tag.One;",
        "  let code: i64 = 0;",
        "  switch (t) {",
        "    case Tag.One: code = 1; break;",
        "    case Tag.Two: code = 2; break;",
        "    case Tag.Three: code = 3; break;",
        "  }",
        "  const fn1 = (v: i64): i64 => v + code;",
        "  const _res = helper(fn1(acc), y);",
        "}",
    ]
    if rng.random() < 0.35:
        return mutate_source(rng, "\n".join(parts) + "\n")
    return "\n".join(parts) + "\n"


def run_cmd(cmd: list[str], timeout: float = 10.0) -> tuple[int, str, str]:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return proc.returncode, proc.stdout, proc.stderr
    except subprocess.TimeoutExpired:
        return -9, "", "TIMEOUT"


def main() -> int:
    ap = argparse.ArgumentParser(description="Fuzz Jolt compiler check/fmt/lint/build")
    ap.add_argument("--jolt", default=str(DEFAULT_JOLT), help="Path to jolt compiler binary")
    ap.add_argument("--count", type=int, default=150, help="Number of fuzz iterations")
    ap.add_argument("--seed", type=int, default=42, help="PRNG seed")
    ap.add_argument("--build-every", type=int, default=15, help="Also run jolt build on valid cases every N iterations")
    args = ap.parse_args()

    jolt = pathlib.Path(args.jolt).resolve()
    if not jolt.exists():
        print(f"error: compiler binary not found at {jolt}", file=sys.stderr)
        return 2

    rng = random.Random(args.seed)
    seeds = collect_seeds()
    if not seeds:
        print("error: no seed files found in tests/", file=sys.stderr)
        return 2

    started = time.monotonic()
    checked = 0
    formatted = 0
    linted = 0
    built = 0
    crashes: list[tuple[int, str, str, str]] = []

    with tempfile.TemporaryDirectory(prefix="jolt-fuzz-") as tmp:
        tmp_path = pathlib.Path(tmp)
        for i in range(args.count):
            if i % 3 == 0:
                src = gen_valid_program(rng)
            else:
                base = rng.choice(seeds)
                src = mutate_source(rng, base)
                if rng.random() < 0.4:
                    src = mutate_source(rng, src)

            case_file = tmp_path / f"case_{i}.jt"
            case_file.write_text(src, encoding="utf-8")

            rc, _out, err = run_cmd([str(jolt), "check", "--no-cache", str(case_file)])
            checked += 1
            if is_crash(rc, err):
                crashes.append((i, "check", err.strip()[:400], src))
                break

            rc_lint, _lout, lerr = run_cmd([str(jolt), "lint", str(case_file)])
            linted += 1
            if is_crash(rc_lint, lerr):
                crashes.append((i, "lint", lerr.strip()[:400], src))
                break

            fmt_file = tmp_path / f"fmt_{i}.jt"
            fmt_file.write_text(src, encoding="utf-8")
            rc_fmt, _fout, ferr = run_cmd([str(jolt), "fmt", str(fmt_file)])
            formatted += 1
            if is_crash(rc_fmt, ferr):
                crashes.append((i, "fmt", ferr.strip()[:400], src))
                break
            if rc_fmt == 0:
                first_fmt = fmt_file.read_text(encoding="utf-8")
                rc_fmt2, _fout2, ferr2 = run_cmd([str(jolt), "fmt", "--check", str(fmt_file)])
                if is_crash(rc_fmt2, ferr2) or rc_fmt2 != 0:
                    crashes.append((i, "fmt-idempotent", f"rc={rc_fmt2} {ferr2.strip()[:300]}", first_fmt))
                    break

            if rc == 0 and args.build_every > 0 and (i % args.build_every == 0) and "function main" in src:
                out_bin = tmp_path / f"bin_{i}"
                rc_b, _bout, berr = run_cmd([str(jolt), "build", "--no-cache", str(case_file), "-o", str(out_bin)], timeout=20.0)
                built += 1
                if is_crash(rc_b, berr):
                    crashes.append((i, "build", berr.strip()[:400], src))
                    break

    elapsed = time.monotonic() - started
    if crashes:
        idx, stage, msg, src = crashes[0]
        print(f"FAIL case #{idx} at stage `{stage}`: {msg}", file=sys.stderr)
        print("--- reproducer ---", file=sys.stderr)
        print(src, file=sys.stderr)
        return 1

    print(
        f"fuzz ok: {checked} check, {linted} lint, {formatted} fmt (idempotent), {built} build "
        f"in {elapsed:.1f}s (seed={args.seed}, 0 crashes)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
