#!/usr/bin/env python3
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TESTS_DIR = os.path.join(ROOT, "tests")
JOLT = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "build", "jolt"))
RUNTIME = os.path.abspath(
    sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, "build", "libjolt_core.a")
)

ENV = os.environ.copy()
ENV["JOLT_RUNTIME_LIB"] = RUNTIME
ENV["JOLT_NO_CACHE"] = "1"


def run(cmd, cwd=ROOT, env=None, input_bytes=None, timeout=60):
    merged = ENV.copy()
    if env:
        merged.update(env)
    return subprocess.run(
        cmd, cwd=cwd, env=merged, input=input_bytes, capture_output=True, timeout=timeout
    )


def check(name, fn):
    t0 = time.time()
    try:
        fn()
        print(f"[PASS] {name} ({time.time() - t0:.2f}s)")
        return True
    except Exception as ex:
        print(f"[FAIL] {name}: {ex}")
        return False


def collect_programs(directory):
    out = []
    for root, dirs, files in os.walk(directory):
        dirs[:] = sorted(d for d in dirs if d != "parts")
        for f in sorted(files):
            if f.endswith(".jt"):
                out.append(os.path.join(root, f))
    return sorted(out)


def test_conformance():
    programs_dir = os.path.join(TESTS_DIR, "programs")
    files = collect_programs(programs_dir)
    disputed_path = os.path.join(TESTS_DIR, "DISPUTED.md")
    disputed = open(disputed_path).read() if os.path.exists(disputed_path) else ""
    tmpdir = tempfile.mkdtemp(prefix="jolt-conf-")

    def run_one(path):
        rel = os.path.relpath(path, TESTS_DIR).replace("\\", "/")
        text = open(path, "r", encoding="utf-8").read()
        expected = []
        pending = []
        printed = []
        pending_stop = None
        stop = None
        for li, raw in enumerate(text.splitlines()):
            line = raw.strip()
            if line.startswith("// prints:"):
                s = line[len("// prints:"):]
                if s.startswith(" "):
                    s = s[1:]
                printed.append(s)
            elif line.startswith("// error: "):
                pending.append(line[len("// error: "):])
            elif line.startswith("// stops: "):
                pending_stop = line[len("// stops: "):]
            else:
                for e in pending:
                    expected.append((li + 1, e))
                pending.clear()
                if pending_stop is not None:
                    stop = (li + 1, pending_stop)
                    pending_stop = None

        runs = (len(expected) == 0) and (len(printed) > 0 or stop is not None)
        if runs:
            out_bin = os.path.join(tmpdir, rel.replace("/", "-"))
            p = subprocess.run(
                [JOLT, "build", "--runtime-lib", RUNTIME, rel, "-o", out_bin],
                cwd=TESTS_DIR,
                env=ENV,
                capture_output=True,
                text=True,
                timeout=120,
            )
            if p.returncode != 0:
                return (rel, False, f"build failed (rc={p.returncode}):\n{p.stderr[:400]}{p.stdout[:200]}")
            env = os.environ.copy()
            env["JOLT_CHECK_MEMORY"] = "1"
            r = subprocess.run([out_bin], cwd=TESTS_DIR, env=env, capture_output=True, text=True, timeout=30)
            try:
                os.remove(out_bin)
            except OSError:
                pass
            want_out = "".join(line + "\n" for line in printed)
            probs = []
            if r.stdout != want_out:
                probs.append(f"stdout mismatch:\n  want: {want_out!r}\n  got:  {r.stdout!r}")
            if stop is None:
                if r.returncode != 0:
                    probs.append(f"expected exit 0, got {r.returncode}:\n{r.stderr[:400]}")
            else:
                s_line, s_bug = stop
                bug_hdr = f"bug[{s_bug}]"
                place = f" --> {rel}:{s_line}:"
                if not (r.returncode == 70 and r.stderr.startswith(bug_hdr) and place in r.stderr):
                    probs.append(
                        f"expected stop line {s_line} bug[{s_bug}], got rc={r.returncode}:\n{r.stderr[:400]}"
                    )
            return (rel, len(probs) == 0, "\n".join(probs))

        p = subprocess.run(
            [JOLT, "check", rel],
            cwd=TESTS_DIR,
            env=ENV,
            capture_output=True,
            text=True,
            timeout=30,
        )
        found = []
        lines = (p.stderr + "\n" + p.stdout).splitlines()
        for i, line in enumerate(lines):
            m = re.match(r"^error\[([^\]]+)\]:", line)
            if m:
                code = m.group(1)
                ln = -1
                if i + 1 < len(lines):
                    m2 = re.search(r"--> .+:(\d+):\d+", lines[i + 1])
                    if m2:
                        ln = int(m2.group(1))
                found.append((ln, code))
        rem = list(expected)
        probs = []
        for f in found:
            if f in rem:
                rem.remove(f)
            else:
                probs.append(f"unexpected error: line {f[0]} {f[1]}")
        for ln, code in rem:
            probs.append(f"missing error: line {ln} {code}")
        if len(expected) == 0 and p.returncode != 0 and not found:
            probs.append(f"check crashed rc={p.returncode}: {p.stderr[:300]}")
        return (rel, len(probs) == 0, "\n".join(probs))

    try:
        passed = 0
        failures = []
        workers = min(os.cpu_count() or 4, 4)
        with ThreadPoolExecutor(max_workers=workers) as ex:
            for rel, ok, msg in ex.map(run_one, files):
                if ok or rel in disputed:
                    passed += 1
                else:
                    failures.append((rel, msg))
        if failures:
            detail = "\n".join(f"{r}: {m}" for r, m in failures[:15])
            raise AssertionError(f"{passed}/{len(files)} passed, {len(failures)} failed:\n{detail}")
        print(f"  {passed}/{len(files)} programs passed")
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)


def test_syntax():
    syntax_dir = os.path.join(ROOT, "tests", "syntax")
    files = []
    for dp, _, fns in os.walk(syntax_dir):
        for fn in sorted(fns):
            if fn.endswith(".jt"):
                files.append(os.path.join(dp, fn))
    files.sort()
    assert files, "no syntax tests found"
    tmpdir = tempfile.mkdtemp(prefix="jolt-syntax-")
    try:
        failures = []
        for idx, path in enumerate(files):
            rel = os.path.relpath(path, ROOT)
            text = open(path, "r", encoding="utf-8").read()
            expect_error = any(line.strip().startswith("// error:") for line in text.splitlines())
            copy_path = os.path.join(tmpdir, f"{idx}_{os.path.basename(path)}")
            shutil.copyfile(path, copy_path)
            p = run([JOLT, "fmt", copy_path])
            if expect_error and p.returncode == 0:
                failures.append(f"{rel}: expected syntax error, but formatted cleanly")
            elif not expect_error and p.returncode != 0:
                err = p.stderr.decode(errors="replace").strip().splitlines()
                failures.append(f"{rel}: {err[0] if err else 'failed'}")
        if failures:
            raise AssertionError(f"{len(failures)}/{len(files)} syntax tests failed:\n" + "\n".join(failures[:10]))
        print(f"  {len(files)}/{len(files)} syntax tests passed")
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)


def test_doc_samples():
    docs = [os.path.join(ROOT, "README.md")]
    docs_dir = os.path.join(ROOT, "docs")
    for dp, _, fns in os.walk(docs_dir):
        for name in sorted(fns):
            if name.endswith(".md"):
                docs.append(os.path.join(dp, name))
    docs.sort()
    tmpdir = tempfile.mkdtemp(prefix="jolt-docs-")
    try:
        sample_files = []
        for doc in docs:
            rel = os.path.relpath(doc, ROOT)
            text = open(doc, "r", encoding="utf-8").read()
            current = None
            first_line = 0
            for idx, line in enumerate(text.splitlines()):
                if current is None:
                    if line.lstrip().startswith("```ts"):
                        first_line = idx + 2
                        current = [""] * (idx + 1)
                elif line.lstrip().startswith("```"):
                    fname = os.path.join(tmpdir, f"{len(sample_files)}_{os.path.basename(doc)}.jt")
                    with open(fname, "w", encoding="utf-8") as fh:
                        fh.write("\n".join(current) + "\n")
                    sample_files.append((f"{rel}:{first_line}", fname))
                    current = None
                else:
                    if line.strip() != "...":
                        current.append(line.replace("{ ... }", "{     }"))
                    else:
                        current.append("")
        assert sample_files, "no code samples found"
        failures = []
        checked_std = 0
        for label, fname in sample_files:
            p = run([JOLT, "fmt", fname])
            if p.returncode != 0:
                failures.append(f"{label}: {p.stderr.decode(errors='replace').strip()}")
                continue
            if label.startswith("docs/reference/std/"):
                src = open(fname, "r", encoding="utf-8").read()
                if "function main(" in src:
                    checked_std += 1
                    c = run([JOLT, "check", fname])
                    if c.returncode != 0:
                        failures.append(f"{label} (jolt check): {c.stderr.decode(errors='replace').strip()}")
        if failures:
            raise AssertionError(f"{len(failures)}/{len(sample_files)} doc samples failed:\n" + "\n".join(failures[:10]))
        print(f"  {len(sample_files)} doc samples parsed and formatted ({checked_std} std examples typechecked)")
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)


def test_freestanding():
    tmp = tempfile.mkdtemp(prefix="jolt-freestanding-")
    try:
        os.makedirs(os.path.join(tmp, "src"))
        open(os.path.join(tmp, "jolt.json"), "w").write(
            '{\n  "name": "bare",\n  "entry": "src/main.jt",\n  "runtime": "none",\n  "unsafe": true\n}\n'
        )
        open(os.path.join(tmp, "src", "main.jt"), "w").write("""import { wrap, clamp, safe } from "std/math";
import { Pointer, volatile, Atomic, sizeOf, alignOf } from "std/mem";

@extern("C")
declare function write(fd: i32, buf: Pointer<u8>, count: usize): isize;

@packed
type Header = { kind: u8; length: u32 };

@align(16)
type Aligned = { value: u64 };

function checkHeader(h: Header): Result<u8, i32> {
  if (sizeOf<Header>() !== 5 || alignOf<Aligned>() !== 16) { return Err(1); }
  const w: u8 = wrap.add(250 as u8, 10);
  const c: u8 = clamp.add(250 as u8, 20);
  const s = safe.add(200 as u8, 100);
  if (w !== 4 || c !== 255 || s !== null) { return Err(2); }
  let reg: u32 = 1;
  const ptr = Pointer.of(reg);
  unsafe volatile.write(ptr, 7);
  if (unsafe volatile.read(ptr) !== 7) { return Err(3); }
  const counter = new Atomic<u64>(10);
  counter.add(5);
  if (counter.load() !== 15 || !counter.compareExchange(15, 20)) { return Err(4); }
  return Ok(h.kind);
}

function main(): Result<void, i32> {
  const h: Header = { kind: 79, length: 4 };
  const first = try checkHeader(h);
  let out: Array<u8, 3> = Array.fill(10);
  out[0] = first;
  out[1] = 75;
  const _n = unsafe write(1, out.pointer(), 3);
  return Ok();
}
""")
        binary = os.path.join(tmp, "bare")
        p = run([JOLT, "build", "-o", binary], cwd=tmp)
        assert p.returncode == 0, p.stderr.decode()
        nm = subprocess.run(["nm", binary], capture_output=True, text=True)
        if nm.returncode == 0:
            for line in nm.stdout.splitlines():
                assert " jolt_" not in line, f"freestanding binary references runtime symbol: {line}"
        r = subprocess.run([binary], capture_output=True, text=True)
        assert r.returncode == 0 and r.stdout == "OK\n", f"rc={r.returncode} out={r.stdout!r}"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_showcase():
    p = run([JOLT, "run", "examples/api_server.jt"], env={"JOLT_CHECK_MEMORY": "1"})
    assert p.returncode == 0 and p.stderr == b"", p.stderr.decode()
    want = 'health: 200 {"status":"ok"}\nunauth: 401\ncreated: 201 201 201 count: 3\nmissing: 404\n'
    assert p.stdout.decode() == want, f"api_server got {p.stdout.decode()!r}"

    tmp = tempfile.mkdtemp(prefix="jolt-jgrep-")
    try:
        os.makedirs(os.path.join(tmp, "sub"))
        os.makedirs(os.path.join(tmp, ".hidden"))
        alpha = os.path.join(tmp, "alpha.txt")
        beta = os.path.join(tmp, "sub", "beta.txt")
        open(alpha, "w").write("hello world\nerror 404\nerror 500\n")
        open(beta, "w").write("ok\nerror 503\n")
        open(os.path.join(tmp, ".hidden", "skip.txt"), "w").write("error 999\n")

        p = run([JOLT, "run", "examples/jgrep.jt", "error [0-9]+", tmp], env={"JOLT_CHECK_MEMORY": "1"})
        assert p.returncode == 0 and p.stderr == b"", p.stderr.decode()
        assert p.stdout.decode() == f"{alpha}:2:error 404\n{alpha}:3:error 500\n{beta}:2:error 503\n"

        p = run([JOLT, "run", "examples/jgrep.jt", "-c", "error [0-9]+", tmp], env={"JOLT_CHECK_MEMORY": "1"})
        assert p.returncode == 0 and p.stdout.decode() == f"{alpha}:2\n{beta}:1\n"

        p = run([JOLT, "run", "examples/jgrep.jt", "-l", "error [0-9]+", tmp], env={"JOLT_CHECK_MEMORY": "1"})
        assert p.returncode == 0 and p.stdout.decode() == f"{alpha}\n{beta}\n"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    p = run([JOLT, "run", "examples/job_scheduler.jt"], env={"JOLT_CHECK_MEMORY": "1"})
    assert p.returncode == 0 and p.stderr == b"", p.stderr.decode()
    assert p.stdout.decode() == "dispatched: 6 firstPriorityId: 2 lastPriorityId: 5\ncompleted: 6 stored: 6 checksum: 3759\n"


def test_https():
    tmp = tempfile.mkdtemp(prefix="jolt-https-")
    srv = None
    try:
        cert = os.path.join(tmp, "cert.pem")
        key = os.path.join(tmp, "key.pem")
        r = subprocess.run(
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
             "-keyout", key, "-out", cert, "-days", "1", "-subj", "/CN=127.0.0.1"],
            capture_output=True,
        )
        assert r.returncode == 0
        py_srv = """
import http.server, ssl, sys
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        b = b'{"tls":"ok","path":"' + self.path.encode() + b'"}'
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)
    def log_message(self, *a): pass
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(sys.argv[1], sys.argv[2])
s = http.server.HTTPServer(("127.0.0.1", 0), H)
s.socket = ctx.wrap_socket(s.socket, server_side=True)
print(s.server_address[1], flush=True)
s.handle_request()
s.handle_request()
s.server_close()
"""
        srv = subprocess.Popen(
            ["python3", "-c", py_srv, cert, key], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True
        )
        port = int(srv.stdout.readline().strip())
        prog = os.path.join(tmp, "main.jt")
        open(prog, "w").write(f'''import {{ Http, HttpError }} from "std/http";
async function main(): Promise<Result<void, HttpError>> {{
  const strict = await Http.fetch("https://127.0.0.1:{port}/secure");
  const ok = try await Http.fetch("https://127.0.0.1:{port}/secure", {{ insecure: true }});
  console.log(strict.ok, ok.status, ok.body);
  return Ok();
}}
''')
        p = run([JOLT, "run", prog], env={"JOLT_CHECK_MEMORY": "1"})
        assert p.returncode == 0, p.stderr.decode()
        assert p.stdout.decode().strip() == 'false 200 {"tls":"ok","path":"/secure"}'

        native_prog = os.path.join(tmp, "native_tls.jt")
        open(native_prog, "w").write(f'''import {{ Http, HttpClient, HttpError, Response }} from "std/http";
async function main(): Promise<Result<void, HttpError>> {{
  const server = try await Http.serve(
    {{ host: "127.0.0.1", port: 0, tls: {{ cert: "{cert}", key: "{key}" }} }},
    (req) => Response.text(`tls:${{req.method}}:${{req.path}}`),
  );
  const base = `https://127.0.0.1:${{server.port}}`;
  const c2 = try await HttpClient.connect(base, {{ insecure: true }});
  const proto2 = c2.protocol();
  const rs = try await Promise.all([c2.fetch("/a"), c2.fetch("/b")]);
  await c2.close();
  const c1 = try await HttpClient.connect(base, {{ insecure: true, protocol: "http1" }});
  const proto1 = c1.protocol();
  const r1 = try await c1.fetch("/one");
  await c1.close();
  const f = try await Http.fetch(`${{base}}/fetch`, {{ insecure: true }});
  await server.close();
  console.log(proto2, rs[0].body, rs[1].body, proto1, r1.body, f.body);
  return Ok();
}}
''')
        p2 = run([JOLT, "run", native_prog], env={"JOLT_CHECK_MEMORY": "1"})
        assert p2.returncode == 0, p2.stderr.decode()
        assert p2.stdout.decode().strip() == "http/2 tls:GET:/a tls:GET:/b http/1.1 tls:GET:/one tls:GET:/fetch"
    finally:
        if srv:
            srv.kill()
            srv.wait()
        shutil.rmtree(tmp, ignore_errors=True)


def test_c_abi():
    tmp = tempfile.mkdtemp(prefix="jolt-cabi-")
    try:
        c_src = os.path.join(tmp, "helper.c")
        c_obj = os.path.join(tmp, "helper.o")
        jt_src = os.path.join(tmp, "main.jt")
        jt_obj = os.path.join(tmp, "main.o")
        out_bin = os.path.join(tmp, "app")
        open(c_src, "w").write("""
#include <stdint.h>
typedef struct { uint8_t r, g, b, a; } Color;
typedef struct { float x, y; } Vec2;
typedef struct { int64_t a; double b; } Pair;
typedef struct { double x, y, w, h; } Rect;
Color blend_color(Color a, Color b) { Color o = {(uint8_t)((a.r+b.r)/2),(uint8_t)((a.g+b.g)/2),(uint8_t)((a.b+b.b)/2),(uint8_t)((a.a+b.a)/2)}; return o; }
Vec2 add_vec2(Vec2 a, Vec2 b) { Vec2 o = {a.x+b.x, a.y+b.y}; return o; }
Pair bump_pair(Pair p, int64_t da, double db) { Pair o = {p.a+da, p.b+db}; return o; }
Rect grow_rect(Rect r, double d) { Rect o = {r.x-d, r.y-d, r.w+2*d, r.h+2*d}; return o; }
""")
        assert subprocess.run(["cc", "-c", "-O2", "-o", c_obj, c_src]).returncode == 0
        open(jt_src, "w").write("""
type Color = { r: u8; g: u8; b: u8; a: u8 };
type Vec2 = { x: f32; y: f32 };
type Pair = { a: i64; b: number };
type Rect = { x: number; y: number; w: number; h: number };
@extern("C") declare function blend_color(a: Color, b: Color): Color;
@extern("C") declare function add_vec2(a: Vec2, b: Vec2): Vec2;
@extern("C") declare function bump_pair(p: Pair, da: i64, db: number): Pair;
@extern("C") declare function grow_rect(r: Rect, delta: number): Rect;
@extern("C") declare function _exit(code: i32): void;
function main() {
  const c = unsafe blend_color({ r: 100, g: 50, b: 20, a: 255 }, { r: 200, g: 150, b: 80, a: 255 });
  const v = unsafe add_vec2({ x: 1.5, y: 2.5 }, { x: 3.5, y: 4.5 });
  const p = unsafe bump_pair({ a: 10, b: 2.5 }, 5, 1.5);
  const r = unsafe grow_rect({ x: 10, y: 20, w: 30, h: 40 }, 5);
  if (c.r === 150 && c.g === 100 && c.b === 50 && c.a === 255 && v.x === 5.0 && v.y === 7.0 && p.a === 15 && p.b === 4.0 && r.x === 5 && r.y === 15 && r.w === 40 && r.h === 50) { return; }
  unsafe _exit(1);
}
""")
        p = run([JOLT, "build", "--runtime", "none", "--emit", "obj", jt_src, "-o", jt_obj])
        assert p.returncode == 0, p.stderr.decode()
        assert subprocess.run(["cc", "-o", out_bin, jt_obj, c_obj]).returncode == 0
        assert subprocess.run([out_bin]).returncode == 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_debug_info():
    tmp = tempfile.mkdtemp(prefix="jolt-dwarf-")
    try:
        helper = os.path.join(tmp, "helper.jt")
        main = os.path.join(tmp, "main.jt")
        dbg = os.path.join(tmp, "app-dbg")
        rel = os.path.join(tmp, "app-rel")
        open(helper, "w").write("export function compute(x: i32, y: i32): i32 { const total: i32 = x + y; return total * 2; }\n")
        open(main, "w").write('import { compute } from "./helper";\nfunction main() { const answer: i32 = compute(10, 11); console.log(answer); }\n')
        p = run([JOLT, "build", main, "-o", dbg])
        assert p.returncode == 0, p.stderr.decode()
        r = subprocess.run([dbg], capture_output=True, text=True)
        assert r.returncode == 0 and r.stdout.strip() == "42"
        d = subprocess.run(["llvm-dwarfdump-18", "--debug-info", "--debug-line", dbg], capture_output=True, text=True)
        assert d.returncode == 0
        for tok in ["DW_TAG_compile_unit", '"jolt"', "main.jt", "helper.jt", "DW_TAG_subprogram", '"compute"', '"total"', '"answer"']:
            assert tok in d.stdout, f"missing {tok} in DWARF"
        p = run([JOLT, "build", "--release", main, "-o", rel])
        assert p.returncode == 0, p.stderr.decode()
        r = subprocess.run([rel], capture_output=True, text=True)
        assert r.returncode == 0 and r.stdout.strip() == "42"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_jolt_test_and_packages():
    tmp = tempfile.mkdtemp(prefix="jolt-pkg-")
    try:
        open(os.path.join(tmp, "math.test.jt"), "w").write("""import { test, expect } from "std/test";
test("addition", () => {
  expect(2 + 2).toBe(4);
});
test("strings", () => {
  expect("jolt".toUpperCase()).toBe("JOLT");
});
""")
        p = run([JOLT, "test", tmp])
        assert p.returncode == 0, p.stdout.decode() + p.stderr.decode()
        assert "1 file, 0 failed" in p.stdout.decode()

        # Path + git dependencies + lockfile
        app = os.path.join(tmp, "app")
        lib = os.path.join(tmp, "mylib")
        git_pkg = os.path.join(tmp, "greet_repo")
        os.makedirs(app)
        os.makedirs(os.path.join(lib, "src"))
        os.makedirs(os.path.join(git_pkg, "src"))
        open(os.path.join(lib, "jolt.json"), "w").write('{"name":"mylib","version":"0.1.0","entry":"src/lib.jt"}\n')
        open(os.path.join(lib, "src", "lib.jt"), "w").write('export function greet(who: string): string { return `hi ${who}`; }\n')
        open(os.path.join(git_pkg, "jolt.json"), "w").write('{"name":"greet","version":"1.0.0","entry":"src/lib.jt"}\n')
        open(os.path.join(git_pkg, "src", "lib.jt"), "w").write('export function shout(who: string): string { return who.toUpperCase(); }\n')
        for git_args in [
            ["init", "-q"],
            ["config", "user.name", "Test"],
            ["config", "user.email", "test@example.com"],
            ["add", "."],
            ["commit", "-q", "-m", "initial"],
            ["tag", "v1.0.0"],
        ]:
            assert subprocess.run(["git"] + git_args, cwd=git_pkg).returncode == 0

        assert run([JOLT, "init", "app"], cwd=app).returncode == 0
        assert run([JOLT, "add", "mylib", "--path", "../mylib"], cwd=app).returncode == 0
        assert run([JOLT, "add", "greet", "--git", f"file://{git_pkg}", "--tag", "v1.0.0"], cwd=app).returncode == 0
        assert run([JOLT, "install"], cwd=app).returncode == 0
        # Deterministic lockfile order (`greet` before `mylib`) + `--frozen` verification
        lock_text = open(os.path.join(app, "jolt.lock")).read()
        assert lock_text.index('"greet"') < lock_text.index('"mylib"'), lock_text
        p_frozen = run([JOLT, "install", "--frozen"], cwd=app)
        assert p_frozen.returncode == 0, p_frozen.stdout.decode() + p_frozen.stderr.decode()
        open(os.path.join(app, "src", "main.jt"), "w").write(
            'import { greet } from "mylib";\nimport { shout } from "greet";\nfunction main() { console.log(greet(shout("selfhost"))); }\n'
        )
        p = run([JOLT, "run"], cwd=app, env={"JOLT_CHECK_MEMORY": "1"})
        assert p.returncode == 0, p.stderr.decode()
        assert p.stdout.decode().strip() == "hi SELFHOST"

        # `jolt remove` updates manifest, lockfile, and cleans cloned git dir
        assert run([JOLT, "remove", "greet"], cwd=app).returncode == 0
        assert not os.path.exists(os.path.join(app, ".jolt", "deps", "greet"))
        assert '"greet"' not in open(os.path.join(app, "jolt.json")).read()
        assert '"greet"' not in open(os.path.join(app, "jolt.lock")).read()
        assert run([JOLT, "install", "--frozen"], cwd=app).returncode == 0
        # Corrupting lockfile must cause `--frozen` to reject
        open(os.path.join(app, "jolt.lock"), "w").write('{"version": 1, "packages": {}}\n')
        assert run([JOLT, "install", "--frozen"], cwd=app).returncode != 0

        # Shorthand `jolt add`: URL-only (#tag), path-only, and alias + URL
        short_app = os.path.join(tmp, "short_app")
        os.makedirs(short_app)
        assert run([JOLT, "init", "short_app"], cwd=short_app).returncode == 0
        p1 = run([JOLT, "add", "../mylib"], cwd=short_app)
        assert p1.returncode == 0, p1.stderr.decode()
        p2 = run([JOLT, "add", f"file://{git_pkg}#v1.0.0"], cwd=short_app)
        assert p2.returncode == 0, p2.stderr.decode()
        p3 = run([JOLT, "add", "yell", f"file://{git_pkg}"], cwd=short_app)
        assert p3.returncode == 0, p3.stderr.decode()
        open(os.path.join(short_app, "src", "main.jt"), "w").write(
            'import { greet } from "mylib";\nimport { shout } from "greet";\nimport { shout as yellShout } from "yell";\n'
            'function main() { console.log(greet(shout("ok")), yellShout("go")); }\n'
        )
        pr = run([JOLT, "run"], cwd=short_app, env={"JOLT_CHECK_MEMORY": "1"})
        assert pr.returncode == 0, pr.stderr.decode()
        assert pr.stdout.decode().strip() == "hi OK GO"

        # Capability permission attenuation
        leaf = os.path.join(tmp, "leaf")
        mid = os.path.join(tmp, "mid")
        perm_app = os.path.join(tmp, "perm_app")
        os.makedirs(os.path.join(leaf, "src"))
        os.makedirs(os.path.join(mid, "src"))
        os.makedirs(os.path.join(perm_app, "src"))
        open(os.path.join(leaf, "jolt.json"), "w").write('{"name":"leaf","version":"0.1.0","entry":"src/lib.jt"}\n')
        open(os.path.join(leaf, "src", "lib.jt"), "w").write('import { Fs } from "std/fs";\nexport function has(p: string): boolean { return Fs.exists(p); }\n')
        open(os.path.join(mid, "jolt.json"), "w").write('{"name":"mid","version":"0.1.0","entry":"src/lib.jt","dependencies":{"leaf":{"path":"../leaf","allow":["fs"]}}}\n')
        open(os.path.join(mid, "src", "lib.jt"), "w").write('import { has } from "leaf";\nexport function check(p: string): boolean { return has(p); }\n')
        open(os.path.join(perm_app, "jolt.json"), "w").write('{"name":"perm_app","version":"0.1.0","entry":"src/main.jt","dependencies":{"mid":{"path":"../mid"}}}\n')
        open(os.path.join(perm_app, "src", "main.jt"), "w").write('import { check } from "mid";\nfunction main() { console.log(check("x")); }\n')
        p = run([JOLT, "check"], cwd=perm_app)
        assert p.returncode != 0 and "permission-denied" in p.stderr.decode(), p.stderr.decode()

        # Package registry: publish (--dry-run + local file://), semver range add, frozen install, sha256 tamper check
        reg_dir = os.path.join(tmp, "registry")
        os.makedirs(reg_dir)
        reg_url = f"file://{reg_dir}"

        pub_pkg = os.path.join(tmp, "mathkit")
        os.makedirs(os.path.join(pub_pkg, "src"))
        open(os.path.join(pub_pkg, "jolt.json"), "w").write(
            '{"name":"mathkit","version":"1.2.0","entry":"src/lib.jt"}\n'
        )
        open(os.path.join(pub_pkg, "src", "lib.jt"), "w").write(
            "export function triple(n: number): number { return n * 3; }\n"
        )
        p_dry = run([JOLT, "publish", "--dry-run"], cwd=pub_pkg)
        assert p_dry.returncode == 0 and "dry-run: packaged" in p_dry.stdout.decode(), p_dry.stderr.decode()
        p_pub1 = run([JOLT, "publish", "--registry", reg_url], cwd=pub_pkg)
        assert p_pub1.returncode == 0, p_pub1.stderr.decode()
        # Re-publishing the same version must fail
        assert run([JOLT, "publish", "--registry", reg_url], cwd=pub_pkg).returncode != 0

        # Publish v1.3.0 and v2.0.0 to verify semver range resolution (`^1.2.0` -> `1.3.0`, not `2.0.0`)
        open(os.path.join(pub_pkg, "jolt.json"), "w").write(
            '{"name":"mathkit","version":"1.3.0","entry":"src/lib.jt"}\n'
        )
        open(os.path.join(pub_pkg, "src", "lib.jt"), "w").write(
            "export function triple(n: number): number { return n * 3 + 1; }\n"
        )
        assert run([JOLT, "publish", "--registry", reg_url], cwd=pub_pkg).returncode == 0
        open(os.path.join(pub_pkg, "jolt.json"), "w").write(
            '{"name":"mathkit","version":"2.0.0","entry":"src/lib.jt"}\n'
        )
        open(os.path.join(pub_pkg, "src", "lib.jt"), "w").write(
            "export function triple(n: number): number { return n * 30; }\n"
        )
        assert run([JOLT, "publish", "--registry", reg_url], cwd=pub_pkg).returncode == 0

        reg_app = os.path.join(tmp, "reg_app")
        os.makedirs(reg_app)
        assert run([JOLT, "init", "reg_app"], cwd=reg_app).returncode == 0
        p_add = run([JOLT, "add", "mathkit@^1.2.0", "--registry", reg_url], cwd=reg_app)
        assert p_add.returncode == 0, p_add.stderr.decode()
        lock_txt = open(os.path.join(reg_app, "jolt.lock")).read()
        assert '"kind": "registry"' in lock_txt and '"1.3.0@' in lock_txt, lock_txt
        open(os.path.join(reg_app, "src", "main.jt"), "w").write(
            'import { triple } from "mathkit";\nfunction main() { console.log(triple(10)); }\n'
        )
        p_run = run([JOLT, "run"], cwd=reg_app, env={"JOLT_CHECK_MEMORY": "1"})
        assert p_run.returncode == 0 and p_run.stdout.decode().strip() == "31", p_run.stderr.decode()
        p_tree = run([JOLT, "tree"], cwd=reg_app)
        assert p_tree.returncode == 0 and "mathkit v1.3.0" in p_tree.stdout.decode(), p_tree.stdout.decode()
        assert run([JOLT, "install", "--frozen"], cwd=reg_app).returncode == 0

        # Tampering with tarball in registry must fail sha256 verification
        tar_path = os.path.join(reg_dir, "tarballs", "mathkit-1.3.0.tar.gz")
        with open(tar_path, "ab") as tf:
            tf.write(b"tamper")
        assert run([JOLT, "install", "--frozen"], cwd=reg_app).returncode != 0

        # Incremental check cache: clean check populates .jolt/cache/check and invalidates on edit
        chk_env = {"JOLT_NO_CACHE": ""}
        p_chk1 = run([JOLT, "check"], cwd=reg_app, env=chk_env)
        assert p_chk1.returncode == 0, p_chk1.stderr.decode()
        check_cache = os.path.join(reg_app, ".jolt", "cache", "check")
        assert os.path.isdir(check_cache) and len(os.listdir(check_cache)) >= 1
        p_chk2 = run([JOLT, "check"], cwd=reg_app, env=chk_env)
        assert p_chk2.returncode == 0, p_chk2.stderr.decode()
        open(os.path.join(reg_app, "src", "main.jt"), "w").write(
            'function main() { const x: number = "bad"; console.log(x); }\n'
        )
        assert run([JOLT, "check"], cwd=reg_app, env=chk_env).returncode != 0

        # VS Code .vsix packager produces a valid archive
        vsix_out = os.path.join(tmp, "jolt.vsix")
        p_vsix = run(["python3", os.path.join(ROOT, "scripts", "package_vscode.py"), "-o", vsix_out])
        assert p_vsix.returncode == 0 and os.path.isfile(vsix_out), p_vsix.stderr.decode()
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_fmt():
    tmp = tempfile.mkdtemp(prefix="jolt-fmt-")
    try:
        f = os.path.join(tmp, "ugly.jt")
        open(f, "w").write("function   main(  ){const   x=1+2;console.log(x);}\n")
        assert run([JOLT, "fmt", "--check", f]).returncode != 0
        assert run([JOLT, "fmt", f]).returncode == 0
        assert run([JOLT, "fmt", "--check", f]).returncode == 0
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_lsp():
    def frame(obj):
        body = json.dumps(obj).encode("utf-8")
        return f"Content-Length: {len(body)}\r\n\r\n".encode("utf-8") + body

    tmp = tempfile.mkdtemp(prefix="jolt-lsp-")
    try:
        helper_path = os.path.join(tmp, "helper.jt")
        main_path = os.path.join(tmp, "main.jt")
        fix_path = os.path.join(tmp, "fix.jt")
        open(helper_path, "w").write(
            "export function helperSum(a: number, b: number): number {\n"
            "  return a + b;\n"
            "}\n"
            "export class Counter {\n"
            "  total: number = 0;\n"
            "  bumpBy(delta: number): number {\n"
            "    this.total += delta;\n"
            "    return this.total;\n"
            "  }\n"
            "}\n"
            "export enum Mode {\n"
            "  Fast,\n"
            "  Safe,\n"
            "}\n"
        )
        main_text = (
            'import { helperSum } from "./helper.jt";\n'
            'import { Float } from "std/math";\n'
            "function main() {\n"
            "  const x = helperSum(1, 2);\n"
            "  console.log(x, Float.sin(0));\n"
            "}\n"
        )
        fix_text = (
            "function main() {\n"
            "  const nums = [1, 2, 3];\n"
            "  const bad: number[] = nums.slice(1);\n"
            "  console.log(bad.length);\n"
            "}\n"
        )
        open(main_path, "w").write(main_text)
        open(fix_path, "w").write(fix_text)
        root_uri = f"file://{tmp}"
        uri = f"file://{main_path}"
        helper_uri = f"file://{helper_path}"
        fix_uri = f"file://{fix_path}"
        helper_text = open(helper_path).read()
        msgs = b"".join([
            frame({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"rootUri": root_uri, "capabilities": {}}}),
            frame({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            frame({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {
                    "uri": uri,
                    "languageId": "jolt",
                    "version": 1,
                    "text": main_text,
                }
            }}),
            frame({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {
                    "uri": helper_uri,
                    "languageId": "jolt",
                    "version": 1,
                    "text": helper_text,
                }
            }}),
            frame({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {
                    "uri": fix_uri,
                    "languageId": "jolt",
                    "version": 1,
                    "text": fix_text,
                }
            }}),
            frame({"jsonrpc": "2.0", "id": 2, "method": "textDocument/hover", "params": {
                "textDocument": {"uri": uri}, "position": {"line": 3, "character": 14}
            }}),
            frame({"jsonrpc": "2.0", "id": 3, "method": "textDocument/definition", "params": {
                "textDocument": {"uri": uri}, "position": {"line": 3, "character": 14}
            }}),
            frame({"jsonrpc": "2.0", "id": 4, "method": "workspace/symbol", "params": {"query": "helper"}}),
            frame({"jsonrpc": "2.0", "id": 5, "method": "workspace/symbol", "params": {"query": "bumpBy"}}),
            frame({"jsonrpc": "2.0", "id": 6, "method": "textDocument/documentSymbol", "params": {
                "textDocument": {"uri": helper_uri}
            }}),
            frame({"jsonrpc": "2.0", "id": 7, "method": "textDocument/completion", "params": {
                "textDocument": {"uri": uri}, "position": {"line": 1, "character": 27}
            }}),
            frame({"jsonrpc": "2.0", "id": 8, "method": "textDocument/codeAction", "params": {
                "textDocument": {"uri": fix_uri},
                "range": {"start": {"line": 2, "character": 24}, "end": {"line": 2, "character": 37}},
                "context": {"diagnostics": []},
            }}),
            frame({"jsonrpc": "2.0", "id": 9, "method": "shutdown", "params": None}),
            frame({"jsonrpc": "2.0", "method": "exit", "params": None}),
        ])
        p = run([JOLT, "lsp"], input_bytes=msgs, timeout=30)
        assert p.returncode == 0, f"lsp rc={p.returncode} stderr={p.stderr.decode()}"
        out = p.stdout.decode("utf-8", errors="replace")
        assert '"workspaceSymbolProvider":true' in out, out
        assert '"textDocument/publishDiagnostics"' in out
        assert "number" in out
        assert "helper.jt" in out, out
        assert '"helperSum"' in out, out
        assert '"bumpBy"' in out and '"containerName":"Counter"' in out, out
        assert '"children"' in out and '"total"' in out and '"Fast"' in out, out
        assert '"isPreferred":true' in out and '".clone()"' in out, out
        assert '"std/math"' in out, out
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_cross_targets():
    tmp = tempfile.mkdtemp(prefix="jolt-cross-")
    try:
        smoke = os.path.join(ROOT, "scripts", "platform_smoke.jt")
        # Verify object magic bytes + architecture for every supported target (debug -O0 and --release bc)
        targets = [
            ("linux-arm64", lambda b: b[:4] == b"\x7fELF" and b[18:20] == b"\xb7\x00"),
            ("macos-arm64", lambda b: b[:4] == b"\xcf\xfa\xed\xfe" and b[4:8] == b"\x0c\x00\x00\x01"),
            ("macos-x64", lambda b: b[:4] == b"\xcf\xfa\xed\xfe" and b[4:8] == b"\x07\x00\x00\x01"),
            ("ios-arm64", lambda b: b[:4] == b"\xcf\xfa\xed\xfe" and b[4:8] == b"\x0c\x00\x00\x01"),
            ("ios-sim-arm64", lambda b: b[:4] == b"\xcf\xfa\xed\xfe" and b[4:8] == b"\x0c\x00\x00\x01"),
            ("ios-sim-x64", lambda b: b[:4] == b"\xcf\xfa\xed\xfe" and b[4:8] == b"\x07\x00\x00\x01"),
            ("android-arm64", lambda b: b[:4] == b"\x7fELF" and b[18:20] == b"\xb7\x00"),
            ("android-x64", lambda b: b[:4] == b"\x7fELF" and b[18:20] == b"\x3e\x00"),
            ("windows-x64", lambda b: b[:2] == b"\x64\x86"),
            ("windows-arm64", lambda b: b[:2] == b"\x64\xaa"),
        ]
        for triple, check_hdr in targets:
            obj = os.path.join(tmp, f"app-{triple}.o")
            bc = os.path.join(tmp, f"app-{triple}.bc")
            p = run([JOLT, "build", "--target", triple, "--emit", "obj", smoke, "-o", obj])
            assert p.returncode == 0, f"{triple} obj failed: {p.stderr.decode()}"
            data = open(obj, "rb").read(64)
            assert check_hdr(data), f"{triple} unexpected object header: {data[:20].hex()}"
            p_bc = run([JOLT, "build", "--release", "--target", triple, "--emit", "bc", smoke, "-o", bc])
            assert p_bc.returncode == 0, f"{triple} bc failed: {p_bc.stderr.decode()}"
            bc_hdr = open(bc, "rb").read(24)
            is_bc = bc_hdr[:4] == b"BC\xc0\xde" or (
                bc_hdr[:4] == b"\xde\xc0\x17\x0b" and bc_hdr[20:24] == b"BC\xc0\xde"
            )
            assert is_bc, f"{triple} invalid bitcode magic: {bc_hdr[:24].hex()}"

        # Verify dead OS branches are folded away even in -O0 debug objects
        if shutil.which("llvm-nm-18"):
            hygiene = [
                ("macos-arm64", ["__errno_location", "__errno", "getrandom", "BCryptGenRandom", "CreateProcessA", "jolt_target_os_id"]),
                ("ios-arm64", ["__errno_location", "__errno", "getrandom", "BCryptGenRandom", "CreateProcessA", "jolt_target_os_id"]),
                ("android-arm64", ["__errno_location", "__error", "arc4random_buf", "BCryptGenRandom", "CreateProcessA", "jolt_target_os_id"]),
                ("windows-x64", ["__errno_location", "__errno", "__error", "getrandom", "arc4random_buf", "fork", "dlopen", "pthread_create", "jolt_target_os_id"]),
                ("windows-arm64", ["__errno_location", "__errno", "__error", "getrandom", "arc4random_buf", "fork", "dlopen", "pthread_create", "jolt_target_os_id"]),
            ]
            for triple, forbidden in hygiene:
                nm = subprocess.run(["llvm-nm-18", "-u", os.path.join(tmp, f"app-{triple}.o")], capture_output=True, text=True)
                assert nm.returncode == 0, f"llvm-nm-18 failed on {triple}"
                syms = {line.strip().split()[-1] for line in nm.stdout.splitlines() if line.strip()}
                for bad in forbidden:
                    assert bad not in syms and f"_{bad}" not in syms, f"{triple} leaked foreign symbol {bad}"

        # Verify --emit shared and --emit static callable from C
        lib_src = os.path.join(ROOT, "scripts", "shared_lib_smoke.jt")
        so_path = os.path.join(tmp, "libsmoke.so")
        a_path = os.path.join(tmp, "libsmoke.a")
        p_so = run([JOLT, "build", "--release", "--runtime", "none", "--emit", "shared", lib_src, "-o", so_path])
        assert p_so.returncode == 0 and os.path.exists(so_path), f"--emit shared failed: {p_so.stderr.decode()}"
        p_a = run([JOLT, "build", "--release", "--runtime", "none", "--emit", "static", lib_src, "-o", a_path])
        assert p_a.returncode == 0 and os.path.exists(a_path), f"--emit static failed: {p_a.stderr.decode()}"
        caller_c = os.path.join(tmp, "caller.c")
        open(caller_c, "w").write(
            '#include <stdio.h>\n'
            'extern int jolt_add_i32(int a, int b);\n'
            'extern int jolt_mul_i32(int a, int b);\n'
            'int main(void) { printf("%d %d\\n", jolt_add_i32(20, 22), jolt_mul_i32(6, 7)); return 0; }\n'
        )
        for label, extra in [
            ("shared", [so_path, f"-Wl,-rpath,{tmp}"]),
            ("static", [a_path]),
        ]:
            bin_path = os.path.join(tmp, f"caller_{label}")
            cc = subprocess.run(["cc", caller_c] + extra + ["-o", bin_path], capture_output=True, text=True)
            assert cc.returncode == 0, f"C link ({label}) failed: {cc.stderr}"
            out = subprocess.run([bin_path], capture_output=True, text=True)
            assert out.returncode == 0 and out.stdout.strip() == "42 42", f"C FFI ({label}) failed: {out.stdout} {out.stderr}"

        # Live Linux ARM64 cross-link + QEMU execution when toolchain is available
        if shutil.which("aarch64-linux-gnu-gcc") and shutil.which("qemu-aarch64-static"):
            arm_core_o = os.path.join(tmp, "core_arm64.o")
            arm_core_a = os.path.join(tmp, "libjolt_core_arm64.a")
            p_ac = run([JOLT, "build", "--release", "--runtime", "none", "--target", "linux-arm64", "--emit", "obj", os.path.join(ROOT, "lib", "core", "mod.jt"), "-o", arm_core_o])
            assert p_ac.returncode == 0, f"linux-arm64 core failed: {p_ac.stderr.decode()}"
            subprocess.run(["ar", "rcs", arm_core_a, arm_core_o], check=True)
            arm_bin = os.path.join(tmp, "smoke_arm64")
            p_ab = run([JOLT, "build", "--release", "--no-cache", "--target", "linux-arm64", "--runtime-lib", arm_core_a, smoke, "-o", arm_bin])
            assert p_ab.returncode == 0, f"linux-arm64 link failed: {p_ab.stderr.decode()}"
            q_out = subprocess.run(["qemu-aarch64-static", "-L", "/usr/aarch64-linux-gnu", arm_bin], cwd=tmp, capture_output=True, text=True, timeout=60)
            assert q_out.returncode == 0, f"linux-arm64 qemu failed: {q_out.stdout}\n{q_out.stderr}"
            assert "target=linux/aarch64" in q_out.stdout and "ALL_PLATFORM_CHECKS_PASSED" in q_out.stdout, q_out.stdout

        # Live Windows x64 cross-link + Wine execution when toolchain is available
        if shutil.which("x86_64-w64-mingw32-gcc") and shutil.which("wine"):
            win_core_o = os.path.join(tmp, "core_win.o")
            win_core_a = os.path.join(tmp, "libjolt_core_win.a")
            p_wc = run([JOLT, "build", "--release", "--runtime", "none", "--target", "windows-x64", "--emit", "obj", os.path.join(ROOT, "lib", "core", "mod.jt"), "-o", win_core_o])
            assert p_wc.returncode == 0, f"windows-x64 core failed: {p_wc.stderr.decode()}"
            subprocess.run(["ar", "rcs", win_core_a, win_core_o], check=True)
            win_exe = os.path.join(tmp, "smoke_win.exe")
            p_wb = run([JOLT, "build", "--release", "--no-cache", "--target", "windows-x64", "--runtime-lib", win_core_a, smoke, "-o", win_exe])
            assert p_wb.returncode == 0, f"windows-x64 link failed: {p_wb.stderr.decode()}"
            if shutil.which("llvm-objdump-18"):
                pe = subprocess.run(["llvm-objdump-18", "-p", win_exe], capture_output=True, text=True)
                assert "winpthread" not in pe.stdout.lower(), f"Windows binary unexpectedly links winpthread:\n{pe.stdout}"
            w_env = os.environ.copy()
            w_env["WINEDEBUG"] = "-all"
            w_out = subprocess.run(["wine", win_exe], cwd=tmp, env=w_env, capture_output=True, text=True, timeout=60)
            assert w_out.returncode == 0, f"windows-x64 wine failed: {w_out.stdout}\n{w_out.stderr}"
            assert "target=windows/x86_64" in w_out.stdout and "ALL_PLATFORM_CHECKS_PASSED" in w_out.stdout, w_out.stdout

        # Verify @target conditional compilation across targets, extern/layout combos, and check cache isolation
        target_dir = os.path.join(tmp, "cond")
        os.makedirs(target_dir, exist_ok=True)
        open(os.path.join(target_dir, "jolt.json"), "w").write(
            '{\n  "name": "cond-test",\n  "entry": "main.jt",\n  "unsafe": true\n}\n'
        )
        open(os.path.join(target_dir, "unix_only.jt"), "w").write('export function tag(): string { return "unix"; }\n')
        open(os.path.join(target_dir, "win_only.jt"), "w").write('export function tag(): string { return "win"; }\n')
        cond_main = os.path.join(target_dir, "main.jt")
        open(cond_main, "w").write(
            '@target("unix")\n'
            'import { tag } from "./unix_only.jt";\n'
            '@target("windows")\n'
            'import { tag } from "./win_only.jt";\n'
            '@target("ios")\n'
            'import { nope } from "./missing_ios.jt";\n'
            '\n'
            '@target("linux")\n'
            '@extern("C")\n'
            'declare function jolt_test_linux_only(): i32;\n'
            '@target("macos")\n'
            '@extern("C")\n'
            'declare function jolt_test_macos_only(): i32;\n'
            '@target("windows")\n'
            '@extern("C")\n'
            'declare function jolt_test_windows_only(): i32;\n'
            '\n'
            '@target("linux")\n'
            '@layout("C")\n'
            'type NativeHandle = { fd: i32; };\n'
            '@target("!linux")\n'
            '@layout("C")\n'
            'type NativeHandle = { fd: i64; };\n'
            '\n'
            '@target("linux")\n'
            'function probe(): i32 { unsafe { return jolt_test_linux_only(); } }\n'
            '@target("macos")\n'
            'function probe(): i32 { unsafe { return jolt_test_macos_only(); } }\n'
            '@target("windows")\n'
            'function probe(): i32 { unsafe { return jolt_test_windows_only(); } }\n'
            '\n'
            '@target("macos", "aarch64")\n'
            'const TARGET_KIND = "apple-silicon";\n'
            '@target("macos", "!aarch64")\n'
            'const TARGET_KIND = "apple-intel";\n'
            '@target("!macos")\n'
            'const TARGET_KIND = "other";\n'
            '\n'
            'function main(): void {\n'
            '  const h: NativeHandle = { fd: 1 };\n'
            '  console.log(tag(), TARGET_KIND, probe(), h.fd);\n'
            '}\n'
        )
        nm_tool = shutil.which("llvm-nm-21") or shutil.which("llvm-nm-18")
        for tgt, want_sym, bad_syms in [
            ("linux-x64", "jolt_test_linux_only", ["jolt_test_macos_only", "jolt_test_windows_only"]),
            ("macos-arm64", "jolt_test_macos_only", ["jolt_test_linux_only", "jolt_test_windows_only"]),
            ("windows-x64", "jolt_test_windows_only", ["jolt_test_linux_only", "jolt_test_macos_only"]),
        ]:
            pc = run([JOLT, "check", "--target", tgt, cond_main])
            assert pc.returncode == 0, f"@target check --target {tgt} failed:\n{pc.stderr.decode()}"
            obj_p = os.path.join(target_dir, f"cond-{tgt}.o")
            po = run([JOLT, "build", "--target", tgt, "--emit", "obj", cond_main, "-o", obj_p])
            assert po.returncode == 0, f"@target build --target {tgt} --emit obj failed:\n{po.stderr.decode()}"
            if nm_tool:
                nm = subprocess.run([nm_tool, "-u", obj_p], capture_output=True, text=True)
                assert nm.returncode == 0, f"{nm_tool} failed on {obj_p}"
                syms = {line.strip().split()[-1] for line in nm.stdout.splitlines() if line.strip()}
                assert want_sym in syms or f"_{want_sym}" in syms, f"{tgt} missing expected {want_sym}: {syms}"
                for bad in bad_syms:
                    assert bad not in syms and f"_{bad}" not in syms, f"{tgt} leaked inactive @target symbol {bad}"

        # Verify check cache isolates targets (linux-x64 passes, windows-x64 fails even with cache enabled)
        cache_dir = os.path.join(tmp, "cond-cache")
        cache_file = os.path.join(target_dir, "cache_split.jt")
        open(cache_file, "w").write(
            '@target("linux")\n'
            'const VAL: i32 = 1;\n'
            '@target("windows")\n'
            'const VAL: i32 = "wrong";\n'
            'function main(): void { console.log(VAL); }\n'
        )
        cache_env = {"JOLT_NO_CACHE": "0", "JOLT_CACHE_DIR": cache_dir}
        pl = run([JOLT, "check", "--target", "linux-x64", cache_file], env=cache_env)
        assert pl.returncode == 0, f"cached linux-x64 check failed: {pl.stderr.decode()}"
        pw = run([JOLT, "check", "--target", "windows-x64", cache_file], env=cache_env)
        assert pw.returncode == 1, f"cached windows-x64 check should fail on type mismatch, got {pw.returncode}"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_sysroot_cache_and_cgus():
    tmp = tempfile.mkdtemp(prefix="jolt-v074-")
    try:
        # 1. Sysroot lib/std loading via JOLT_STD_DIR
        custom_std = os.path.join(tmp, "std")
        shutil.copytree(os.path.join(ROOT, "lib", "std"), custom_std)
        with open(os.path.join(custom_std, "os.jt"), "a", encoding="utf-8") as fh:
            fh.write('\nexport function sysrootProbe(): string { return "from-sysroot"; }\n')
        probe_src = os.path.join(tmp, "probe.jt")
        open(probe_src, "w").write(
            'import { sysrootProbe } from "std/os";\nfunction main() { console.log(sysrootProbe()); }\n'
        )
        p = run([JOLT, "run", "--no-cache", probe_src], env={"JOLT_STD_DIR": custom_std})
        assert p.returncode == 0 and p.stdout.decode().strip() == "from-sysroot", p.stderr.decode()

        # 2. Content-hashed incremental build cache + invalidation + --no-cache
        cache_dir = os.path.join(tmp, "cache")
        cache_env = {"JOLT_CACHE_DIR": cache_dir, "JOLT_NO_CACHE": ""}
        app_src = os.path.join(tmp, "cached.jt")
        app_bin = os.path.join(tmp, "cached_bin")
        open(app_src, "w").write('function main() { console.log("v1"); }\n')
        p1 = run([JOLT, "build", app_src, "-o", app_bin], env=cache_env)
        assert p1.returncode == 0, p1.stderr.decode()
        entries = os.listdir(cache_dir)
        assert len(entries) == 1, f"expected 1 cache entry, got {entries}"
        assert os.path.exists(os.path.join(cache_dir, entries[0], "manifest.txt"))
        r1 = subprocess.run([app_bin], capture_output=True, text=True)
        assert r1.returncode == 0 and r1.stdout.strip() == "v1"

        # Cache hit rebuild
        p2 = run([JOLT, "build", app_src, "-o", app_bin], env=cache_env)
        assert p2.returncode == 0, p2.stderr.decode()
        r2 = subprocess.run([app_bin], capture_output=True, text=True)
        assert r2.returncode == 0 and r2.stdout.strip() == "v1"

        # Source edit invalidates cache key
        open(app_src, "w").write('function main() { console.log("v2"); }\n')
        p3 = run([JOLT, "build", app_src, "-o", app_bin], env=cache_env)
        assert p3.returncode == 0, p3.stderr.decode()
        r3 = subprocess.run([app_bin], capture_output=True, text=True)
        assert r3.returncode == 0 and r3.stdout.strip() == "v2"
        assert len(os.listdir(cache_dir)) == 2

        # --no-cache writes nothing
        empty_cache = os.path.join(tmp, "nocache")
        p_nc = run([JOLT, "build", "--no-cache", app_src, "-o", app_bin], env={"JOLT_CACHE_DIR": empty_cache, "JOLT_NO_CACHE": ""})
        assert p_nc.returncode == 0 and not os.path.exists(empty_cache)

        # 3. Parallel LLVM CGUs (--jobs 2) with mutable Atomic global, closures, and async tasks
        cgu_src = os.path.join(tmp, "cgu.jt")
        cgu_rel = os.path.join(tmp, "cgu_rel")
        cgu_dbg = os.path.join(tmp, "cgu_dbg")
        open(cgu_src, "w").write("""import { Atomic } from "std/mem";
const TOTAL: Atomic<u64> = new Atomic<u64>(0);
function f1(x: u64): u64 { return x + 1; }
function f2(x: u64): u64 { return f1(x) + 2; }
function f3(x: u64): u64 { return f2(x) + 3; }
function f4(x: u64): u64 { return f3(x) + 4; }
function f5(x: u64): u64 { TOTAL.add(f4(x)); return TOTAL.load(); }
async function worker(v: u64): Promise<u64> { return f5(v); }
async function main() {
  const a = spawn(() => worker(10));
  const b = spawn(() => worker(20));
  const _ra = await a;
  const _rb = await b;
  console.log(TOTAL.load());
}
""")
        for flag, out_bin in [(["--release", "--jobs", "2", "--no-cache"], cgu_rel), (["--jobs", "2", "--no-cache"], cgu_dbg)]:
            pc = run([JOLT, "build"] + flag + [cgu_src, "-o", out_bin])
            assert pc.returncode == 0, f"cgu build {flag} failed: {pc.stderr.decode()}"
            rc = subprocess.run([out_bin], env={**os.environ, "JOLT_CHECK_MEMORY": "1"}, capture_output=True, text=True)
            assert rc.returncode == 0 and rc.stdout.strip() == "50", f"cgu run {flag}: rc={rc.returncode} out={rc.stdout!r} err={rc.stderr!r}"

        # 4. Per-CGU incremental IR cache hits on 1-function edit
        inc_cache = os.path.join(tmp, "inc-cache")
        inc_env = {"JOLT_CACHE_DIR": inc_cache, "JOLT_NO_CACHE": ""}
        inc_src = os.path.join(tmp, "inc_cgu.jt")
        inc_bin = os.path.join(tmp, "inc_bin")
        def make_inc(v0):
            fns = [f"function wf_{k}(x: u64): u64 {{ return x + {v0 if k == 0 else k + 1}; }}" for k in range(24)]
            calls = " + ".join(f"wf_{k}({k})" for k in range(24))
            return "\n".join(fns + [f"function main() {{ console.log({calls}); }}"]) + "\n"
        open(inc_src, "w").write(make_inc(1))
        p_inc1 = run([JOLT, "build", "--release", "--jobs", "4", inc_src, "-o", inc_bin], env=inc_env)
        assert p_inc1.returncode == 0, p_inc1.stderr.decode()
        cgu_dir = os.path.join(inc_cache, "cgu")
        before_cgus = set(os.listdir(cgu_dir))
        assert len(before_cgus) == 4, f"expected 4 cached CGUs, got {before_cgus}"
        open(inc_src, "w").write(make_inc(99))
        p_inc2 = run([JOLT, "build", "--release", "--jobs", "4", inc_src, "-o", inc_bin], env=inc_env)
        assert p_inc2.returncode == 0, p_inc2.stderr.decode()
        after_cgus = set(os.listdir(cgu_dir))
        added_cgus = after_cgus - before_cgus
        assert len(added_cgus) == 1, f"expected 1 rebuilt CGU on 1-fn edit, got {len(added_cgus)}"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_workspaces_and_dx():
    tmp = tempfile.mkdtemp(prefix="jolt-ws-dx-")
    try:
        # 1. Workspace with workspace:true dep + transitive git dep + update + tree + -p + watch
        leaf_repo = os.path.join(tmp, "leaf-repo")
        os.makedirs(os.path.join(leaf_repo, "src"))
        open(os.path.join(leaf_repo, "jolt.json"), "w").write(
            '{\n  "name": "leaf",\n  "version": "0.1.0",\n  "entry": "src/lib.jt"\n}\n'
        )
        open(os.path.join(leaf_repo, "src/lib.jt"), "w").write(
            'export function leafVal(): string { return "leaf-v1"; }\n'
        )
        for cmd in [
            ["git", "init", "-q"],
            ["git", "config", "user.email", "ci@jolt.local"],
            ["git", "config", "user.name", "ci"],
            ["git", "add", "."],
            ["git", "commit", "-q", "-m", "v1"],
        ]:
            subprocess.run(cmd, cwd=leaf_repo, check=True)

        ws = os.path.join(tmp, "ws")
        os.makedirs(os.path.join(ws, "packages/shared/src"))
        os.makedirs(os.path.join(ws, "packages/app/src"))
        open(os.path.join(ws, "jolt.json"), "w").write(
            '{\n  "name": "mono",\n  "version": "1.0.0",\n  "workspaces": ["packages/*"]\n}\n'
        )
        open(os.path.join(ws, "packages/shared/jolt.json"), "w").write(json.dumps({
            "name": "shared",
            "version": "0.2.0",
            "entry": "src/lib.jt",
            "dependencies": {"leaf": {"git": f"file://{leaf_repo}"}},
        }, indent=2) + "\n")
        open(os.path.join(ws, "packages/shared/src/lib.jt"), "w").write(
            'import { leafVal } from "leaf";\nexport function greet(who: string): string { return `${who}:${leafVal()}`; }\n'
        )
        open(os.path.join(ws, "packages/shared/shared.test.jt"), "w").write(
            'import { test, expect } from "std/test";\nimport { greet } from "./src/lib.jt";\ntest("greet", () => { expect(greet("hi")).toBe("hi:leaf-v1"); });\n'
        )
        open(os.path.join(ws, "packages/app/jolt.json"), "w").write(json.dumps({
            "name": "app",
            "version": "0.3.0",
            "entry": "src/main.jt",
            "dependencies": {"shared": {"workspace": True}},
        }, indent=2) + "\n")
        open(os.path.join(ws, "packages/app/src/main.jt"), "w").write(
            'import { greet } from "shared";\nfunction main() { console.log(greet("ws")); }\n'
        )

        p_inst = run([JOLT, "install"], cwd=ws)
        assert p_inst.returncode == 0, p_inst.stderr.decode()
        p_frz = run([JOLT, "install", "--frozen"], cwd=ws)
        assert p_frz.returncode == 0, p_frz.stderr.decode()
        p_tree = run([JOLT, "tree"], cwd=ws)
        assert p_tree.returncode == 0 and "mono v1.0.0 (workspace)" in p_tree.stdout.decode() and "leaf" in p_tree.stdout.decode()
        p_chk = run([JOLT, "check"], cwd=ws)
        assert p_chk.returncode == 0, p_chk.stderr.decode()
        p_tst = run([JOLT, "test", "-p", "shared"], cwd=ws)
        assert p_tst.returncode == 0, p_tst.stderr.decode()

        app_bin = os.path.join(tmp, "ws_app")
        p_bld = run([JOLT, "build", "--no-cache", "-p", "app", "-o", app_bin], cwd=ws)
        assert p_bld.returncode == 0, p_bld.stderr.decode()
        r1 = subprocess.run([app_bin], capture_output=True, text=True)
        assert r1.returncode == 0 and r1.stdout.strip() == "ws:leaf-v1", r1.stdout

        open(os.path.join(leaf_repo, "src/lib.jt"), "w").write(
            'export function leafVal(): string { return "leaf-v2"; }\n'
        )
        for cmd in [["git", "add", "."], ["git", "commit", "-q", "-m", "v2"]]:
            subprocess.run(cmd, cwd=leaf_repo, check=True)
        p_upd = run([JOLT, "update", "leaf"], cwd=ws)
        assert p_upd.returncode == 0, p_upd.stderr.decode()
        p_bld2 = run([JOLT, "build", "--no-cache", "-p", "app", "-o", app_bin], cwd=ws)
        assert p_bld2.returncode == 0, p_bld2.stderr.decode()
        r2 = subprocess.run([app_bin], capture_output=True, text=True)
        assert r2.returncode == 0 and r2.stdout.strip() == "ws:leaf-v2", r2.stdout

        p_watch = run([JOLT, "watch", "--once", "check", "-p", "app"], cwd=ws)
        assert p_watch.returncode == 0, p_watch.stderr.decode()

        # 2. LSP prepareRename, signatureHelp, inlayHint, semanticTokens/full
        def lsp_frame(obj):
            body = json.dumps(obj).encode("utf-8")
            return f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body

        lsp_file = os.path.join(tmp, "dx_lsp.jt")
        lsp_text = (
            "function add(left: i32, right: i32): i32 {\n"
            "  return left + right;\n"
            "}\n"
            "function main() {\n"
            "  const total = add(1, 2);\n"
            "  console.log(total);\n"
            "}\n"
        )
        open(lsp_file, "w").write(lsp_text)
        uri = f"file://{lsp_file}"
        payload = b"".join([
            lsp_frame({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"rootUri": f"file://{tmp}"}}),
            lsp_frame({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            lsp_frame({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "languageId": "jolt", "version": 1, "text": lsp_text}}}),
            lsp_frame({"jsonrpc": "2.0", "id": 2, "method": "textDocument/prepareRename", "params": {"textDocument": {"uri": uri}, "position": {"line": 4, "character": 10}}}),
            lsp_frame({"jsonrpc": "2.0", "id": 3, "method": "textDocument/signatureHelp", "params": {"textDocument": {"uri": uri}, "position": {"line": 4, "character": 23}}}),
            lsp_frame({"jsonrpc": "2.0", "id": 4, "method": "textDocument/inlayHint", "params": {"textDocument": {"uri": uri}, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 7, "character": 0}}}}),
            lsp_frame({"jsonrpc": "2.0", "id": 5, "method": "textDocument/semanticTokens/full", "params": {"textDocument": {"uri": uri}}}),
            lsp_frame({"jsonrpc": "2.0", "id": 6, "method": "shutdown", "params": None}),
            lsp_frame({"jsonrpc": "2.0", "method": "exit", "params": None}),
        ])
        proc = subprocess.run([JOLT, "lsp"], input=payload, env={**os.environ, "JOLT_STD_DIR": os.path.join(ROOT, "lib", "std")}, capture_output=True)
        assert proc.returncode == 0, proc.stderr.decode()
        resps = {}
        raw = proc.stdout
        pos = 0
        while pos < len(raw):
            hend = raw.find(b"\r\n\r\n", pos)
            if hend == -1:
                break
            cl = int(raw[pos:hend].decode("ascii").split(":")[1].strip())
            frame = json.loads(raw[hend + 4:hend + 4 + cl].decode("utf-8"))
            pos = hend + 4 + cl
            if "id" in frame:
                resps[frame["id"]] = frame["result"]
        assert resps[2]["placeholder"] == "total", resps[2]
        assert resps[3]["activeParameter"] == 1 and "add(left: i32, right: i32): i32" in resps[3]["signatures"][0]["label"], resps[3]
        assert len(resps[4]) >= 1 and resps[4][0]["label"] == ": i32", resps[4]
        assert len(resps[5]["data"]) >= 25 and len(resps[5]["data"]) % 5 == 0, resps[5]
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_anomaly_and_stress_suites():
    suites_dir = os.path.join(ROOT, "tests", "suites")
    p = run([JOLT, "test", "--check-memory", "--timing", suites_dir])
    out = p.stdout.decode() + p.stderr.decode()
    assert p.returncode == 0, out
    assert "5 files, 0 failed" in out, out
    assert "14 tests, 0 failed, 1 skipped" in out, out
    assert "5 tests, 0 failed" in out, out
    assert "8 tests, 0 failed" in out, out
    assert "7 tests, 0 failed" in out, out
    assert "2 tests, 0 failed" in out, out

    stdlib_suite = os.path.join(suites_dir, "stdlib_anomalies.test.jt")
    pf = run([JOLT, "test", "--filter", "PikeVM", stdlib_suite])
    fout = pf.stdout.decode() + pf.stderr.decode()
    assert pf.returncode == 0, fout
    assert "1 test, 0 failed" in fout and "PikeVM" in fout, fout

    pb = run([JOLT, "test", "--bench", "--filter", "Sha256", stdlib_suite])
    bout = pb.stdout.decode() + pb.stderr.decode()
    assert pb.returncode == 0, bout
    assert "bench Sha256" in bout and "ns/op" in bout, bout

    tmp = tempfile.mkdtemp(prefix="jolt-ff-")
    try:
        ff_file = os.path.join(tmp, "ff.test.jt")
        open(ff_file, "w").write(
            'import { Assert, test } from "std/test";\n'
            'test("first fails", () => { Assert.fail("boom"); });\n'
            'test("second skipped by fail-fast", () => { Assert.ok(true); });\n'
        )
        pff = run([JOLT, "test", "--fail-fast", ff_file])
        ffout = pff.stdout.decode() + pff.stderr.decode()
        assert pff.returncode != 0, ffout
        assert "1 test, 1 failed" in ffout and "second skipped" not in ffout, ffout
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def test_compiler_fuzz_and_soundness():
    tmp = tempfile.mkdtemp(prefix="jolt-fuzz-")
    try:
        # 1. Adversarial lexer/parser/checker fuzz inputs must never crash or hang.
        adversarial = [
            b"",
            b"   \n\t\r\n",
            b"// only a comment",
            b"/* unterminated comment",
            b'function main() { const s = "unterminated',
            b"function main() { const t = `hello ${1 + ",
            b"function main() { const x = 0x; const y = 0b2; const z = 1e+; }",
            b"function main() { const big = 999999999999999999999999999999999999999; }",
            b'function main() { const bad = "\\xZZ\\u{110000}\\u12"; }',
            b"function main() { " + b"(" * 80 + b"1" + b")" * 80 + b"; }",
            b"function main() { " + b"{" * 80 + b"}" * 80 + b" }",
            b"function main() { const a = " + b"[" * 60 + b"1" + b"]" * 60 + b"; }",
            b"type Deep = " + b"Array<" * 32 + b"number" + b">" * 32 + b";\nfunction main() {}",
            b"type A = B;\ntype B = A;\nfunction main() { const x: A = 1; }",
            b"class Box<T> { inner: Box<Box<T>>?; constructor() { this.inner = null; } }\nfunction main() {}",
            b"function f(a: number, a: string): void {}\nfunction main() { f(1); }",
            b"enum E { A, A }\ninterface I { x: ; }\nclass C implements Unknown { constructor( }",
            b"import { } from ;\nexport { missing } from \"std/nonexistent\";\nfunction main() {}",
            b"function main() { async () => await try catch (e) { unsafe isolate(() => panic()); } }",
            b"function main() { const x = 1 + " + b" + 1" * 200 + b"; }",
            b"function main() { switch (1) { case : default: default: break; } }",
            b"function main() { for (const [a, [b, c]] of ) { continue; } }",
            b"@extern(\"C\") declare function (; @layout(\"C\") type T = { ; };",
            b"function main() { const s = \"\x00\xff\xfe\"; }\n",
            b"const x = ???; const y = a?.b?.?.c; const z = ...x;",
            b"async function main() { const p = Promise.all([1, 2, 3]); await await p; }",
            b"function g<T, T, >(x: T<U>): T { return x; }\nfunction main() { g<>(); }",
            b"class A extends B {}\nclass B extends A {}\nfunction main() {}",
            b"function main() { const o = { a: 1, a: 2, ...123, [bad]: }; }",
            b"function main() { const r = Ok(); const e = Err(); return try r catch; }",
            b"function main() { let x = 1; x += ; x &&= ; x ||= ; x ??= ; }",
            b"function main() { `nested ${`inner ${`deep ${1 + 2}`}`}`; }",
        ]

        seeds = [
            'import { Time } from "std/time";\nasync function run(f: (x: number) => Promise<number>): Promise<number> { return await f(1); }\nasync function main() { const v = await run(async (x) => { await Time.sleep(1); return x + 1; }); console.log(v); }\n',
            'class Box<T> { value: T; constructor(v: T) { this.value = v; } get(): T { return this.value; } }\nfunction main() { const b = new Box<number>(42); console.log(b.get()); }\n',
            'function main() { const m = new Map<string, number>(); m.set("a", 1); const r: Result<number, string> = Ok(2); if (r.ok) { console.log(r.value); } }\n',
            'type Shape = { kind: "circle"; r: number } | { kind: "rect"; w: number; h: number };\nfunction area(s: Shape): number { return s.kind === "circle" ? s.r * s.r : s.w * s.h; }\nfunction main() { console.log(area({ kind: "circle", r: 3 })); }\n',
        ]
        tokens = [
            "async", "await", "function", "class", "interface", "type", "enum", "const", "let",
            "mut", "return", "try", "catch", "if", "else", "while", "for", "switch", "case",
            "Result", "Promise", "Array", "Map", "Set", "Ok", "Err", "null", "true", "false",
            "unsafe", "isolate", "spawn", "=>", "===", "!==", "??", "?.", "...", "<", ">",
            "(", ")", "{", "}", "[", "]", ";", ":", ",", ".", "?", "!", "+", "-", "*", "/",
        ]
        rng = random.Random(0x4A017)
        for i in range(32):
            if i < 16:
                src = seeds[i % len(seeds)]
                cut = rng.randint(1, max(1, len(src) - 1))
                mutated = src[:cut]
                if i % 2 == 1:
                    ins = " ".join(rng.choice(tokens) for _ in range(rng.randint(2, 8)))
                    mutated = src[:cut] + ins + src[cut:]
                adversarial.append(mutated.encode("utf-8"))
            else:
                junk = " ".join(rng.choice(tokens) for _ in range(rng.randint(8, 35)))
                adversarial.append(junk.encode("utf-8"))

        fuzz_files = []
        for idx, data in enumerate(adversarial):
            fp = os.path.join(tmp, f"fuzz_{idx:02d}.jt")
            with open(fp, "wb") as f:
                f.write(data)
            fuzz_files.append((idx, fp))

        def check_one(item):
            idx, fp = item
            try:
                p = run([JOLT, "check", fp], timeout=15)
            except subprocess.TimeoutExpired:
                return f"fuzz_{idx:02d}: check timed out"
            if p.returncode not in (0, 1):
                err = p.stderr.decode("utf-8", errors="replace")[:300]
                return f"fuzz_{idx:02d}: check crashed with rc={p.returncode}: {err}"
            if idx < 16:
                try:
                    pf = run([JOLT, "fmt", "--check", fp], timeout=15)
                except subprocess.TimeoutExpired:
                    return f"fuzz_{idx:02d}: fmt timed out"
                if pf.returncode not in (0, 1):
                    err = pf.stderr.decode("utf-8", errors="replace")[:300]
                    return f"fuzz_{idx:02d}: fmt crashed with rc={pf.returncode}: {err}"
            return None

        with ThreadPoolExecutor(max_workers=4) as pool:
            failures = [r for r in pool.map(check_one, fuzz_files) if r is not None]
        assert not failures, "\n".join(failures)

        # 2. Formatter idempotence & parse preservation across real modules and tricky syntax.
        fmt_sources = [
            (os.path.join(ROOT, "lib", "std", "test.jt"), False),
            (os.path.join(ROOT, "lib", "std", "io", "buffer.jt"), False),
            (os.path.join(ROOT, "lib", "std", "http", "multipart.jt"), False),
            (os.path.join(ROOT, "tests", "suites", "compiler_soundness.test.jt"), False),
        ]
        tricky_path = os.path.join(tmp, "tricky_fmt.jt")
        open(tricky_path, "w").write(
            '@target("unix")\n'
            'import { Time } from "std/time";\n'
            '@target("windows")\n'
            'import { Time } from "std/time";\n'
            '@target("linux","macos")\n'
            'const TARGET_OK=true;\n'
            '@target("!linux","!macos")\n'
            'const TARGET_OK=true;\n'
            'type Pair<A,B>={first:A;second:B;};\n'
            'async function run(cb:(n:number)=>Promise<number>):Promise<number>{return await cb(7);}\n'
            '@target("unix")\n'
            'export { TARGET_OK };\n'
            'async function main(){const p:Pair<number,string>={first:1,second:`hi ${2+3}`};'
            'const v=await run(async(n:number)=>{await Time.sleep(1);return n+p.first;});console.log(v,TARGET_OK);}\n'
        )
        fmt_sources.append((tricky_path, True))

        for idx, (src_path, must_check) in enumerate(fmt_sources):
            dst = os.path.join(tmp, f"fmt_{idx}.jt")
            shutil.copyfile(src_path, dst)
            p1 = run([JOLT, "fmt", dst])
            assert p1.returncode == 0, f"fmt pass 1 failed on {src_path}: {p1.stderr.decode()}"
            pass1 = open(dst, "r").read()
            p2 = run([JOLT, "fmt", dst])
            assert p2.returncode == 0, f"fmt pass 2 failed on {src_path}: {p2.stderr.decode()}"
            pass2 = open(dst, "r").read()
            assert pass1 == pass2, f"jolt fmt is not idempotent on {src_path}"
            pc = run([JOLT, "fmt", "--check", dst])
            assert pc.returncode == 0, f"fmt --check failed after formatting {src_path}: {pc.stderr.decode()}"
            if must_check:
                pchk = run([JOLT, "check", dst])
                assert pchk.returncode == 0, f"jolt check failed after fmt on {src_path}: {pchk.stderr.decode()}"

        # 3. Negative soundness checks: compiler must reject unsound async/view/promise patterns.
        neg_cases = [
            (
                "async_to_void",
                'function run(cb: () => void): void { cb(); }\nfunction main() { run(async () => { console.log(1); }); }\n',
                "type-mismatch",
            ),
            (
                "async_captures_view",
                'function run(cb: () => Promise<number>): Promise<number> { return cb(); }\n'
                'async function main() { const a = [1, 2, 3]; const v = a.slice(0, 2); const n = await run(async () => v.length); console.log(n); }\n',
                "moved-out-of-borrow",
            ),
            (
                "await_in_sync_cb",
                'async function f(): Promise<number> { return 1; }\n'
                'function run(cb: () => number): number { return cb(); }\n'
                'async function main() { console.log(run(() => await f())); }\n',
                "await-outside-async",
            ),
            (
                "promise_in_generic_param",
                'function id<T>(x: T): T { return x; }\n'
                'async function work(): Promise<number> { return 1; }\n'
                'async function main() { const p = id(work()); console.log(await p); }\n',
                "not-built-yet",
            ),
        ]
        for name, code, expected_err in neg_cases:
            nf = os.path.join(tmp, f"neg_{name}.jt")
            open(nf, "w").write(code)
            pn = run([JOLT, "check", nf])
            out = pn.stdout.decode() + pn.stderr.decode()
            assert pn.returncode == 1, f"{name}: expected exit 1, got {pn.returncode}\n{out}"
            assert expected_err in out, f"{name}: expected {expected_err!r} in output:\n{out}"
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    suites = [
        ("Syntax (tests/syntax)", test_syntax),
        ("Conformance (tests/programs + JOLT_CHECK_MEMORY)", test_conformance),
        ("Documentation Code Samples (README + docs/)", test_doc_samples),
        ("Freestanding runtime:none", test_freestanding),
        ("Showcase (api_server, jgrep, job_scheduler)", test_showcase),
        ("HTTPS/TLS (strict + insecure)", test_https),
        ("C ABI (Color, Vec2, Pair, Rect)", test_c_abi),
        ("DWARF Debug Info + Release", test_debug_info),
        ("jolt test + Package Manager + Permissions", test_jolt_test_and_packages),
        ("jolt fmt + --check", test_fmt),
        ("jolt lsp (JSON-RPC stdio)", test_lsp),
        ("Cross-Compilation Targets (ELF/Mach-O/COFF)", test_cross_targets),
        ("Sysroot Stdlib + Build Cache + Parallel CGUs", test_sysroot_cache_and_cgus),
        ("Workspaces + Transitive Deps + Watch + LSP DX", test_workspaces_and_dx),
        ("Anomaly & Stress Suites (jolt test --check-memory)", test_anomaly_and_stress_suites),
        ("Compiler Fuzzing, Fmt Idempotence & Soundness", test_compiler_fuzz_and_soundness),
    ]
    ok_all = True
    for name, fn in suites:
        if not check(name, fn):
            ok_all = False
    sys.exit(0 if ok_all else 1)


if __name__ == "__main__":
    main()
