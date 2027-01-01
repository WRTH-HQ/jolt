#!/usr/bin/env python3
"""Zero-dependency static site generator for the Jolt website and docs."""

from __future__ import annotations

import hashlib
import html
import json
import os
import re
import shutil
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
WEBSITE_DIR = ROOT / "website"
ASSETS_DIR = WEBSITE_DIR / "assets"
DATA_DIR = WEBSITE_DIR / "data"
DIST_DIR = WEBSITE_DIR / "dist"
DOCS_DIR = ROOT / "docs"
REPO_URL = "https://github.com/WRTH-HQ/jolt"
_ASSET_HASHES: dict[str, str] = {}


def _asset_ver(filename: str) -> str:
    if filename not in _ASSET_HASHES:
        data = (ASSETS_DIR / filename).read_bytes()
        _ASSET_HASHES[filename] = hashlib.sha256(data).hexdigest()[:8]
    return _ASSET_HASHES[filename]

def _extract_doc_title(md_path: Path, folder_name: str) -> str:
    for line in md_path.read_text(encoding="utf-8").splitlines():
        m = re.match(r"^#\s+(.+)$", line.strip())
        if m:
            raw = m.group(1).strip()
            mod_m = re.match(r"^Module\s+`([^`]+)`$", raw)
            if mod_m:
                return mod_m.group(1)
            return re.sub(r"`([^`]+)`", r"\1", raw)
    if folder_name == "std":
        return f"std/{md_path.stem}"
    return md_path.stem.replace("-", " ").title()


def _doc_url_for(src_rel: str) -> str:
    rel = Path(src_rel)
    if rel.name == "README.md":
        parent = rel.parent.as_posix()
        return "docs/" if parent == "." else f"docs/{parent}/"
    return f"docs/{rel.with_suffix('').as_posix()}/"


def discover_doc_sections() -> list[tuple[str, str, list[tuple[str, str, str]], bool]]:
    section_dirs = sorted(
        {p.parent for p in DOCS_DIR.rglob("_section.json") if p.parent != DOCS_DIR},
        key=lambda d: (
            json.loads((d / "_section.json").read_text(encoding="utf-8")).get("order", 999),
            d.relative_to(DOCS_DIR).as_posix(),
        ),
    )
    section_dir_set = set(section_dirs)

    sections: list[tuple[str, str, list[tuple[str, str, str]], bool]] = []
    for sdir in section_dirs:
        meta_path = sdir / "_section.json"
        meta = json.loads(meta_path.read_text(encoding="utf-8")) if meta_path.exists() else {}
        section_title = meta.get("title") or sdir.name.replace("-", " ").title()
        nav_key = meta.get("nav") or "docs"
        collapsible = bool(meta.get("collapsible", False))

        items: list[tuple[str, str, str]] = []
        seen: set[str] = set()

        if meta.get("includeRootReadme") and (DOCS_DIR / "README.md").exists():
            label = meta.get("readmeTitle") or _extract_doc_title(DOCS_DIR / "README.md", "")
            items.append(("README.md", label, _doc_url_for("README.md")))
            seen.add("README.md")

        readme = sdir / "README.md"
        if readme.exists():
            rel = readme.relative_to(DOCS_DIR).as_posix()
            label = meta.get("readmeTitle") or _extract_doc_title(readme, sdir.name)
            items.append((rel, label, _doc_url_for(rel)))
            seen.add(rel)

        for entry in meta.get("pages", []):
            fname = entry["file"] if isinstance(entry, dict) else str(entry)
            fpath = sdir / fname
            if fpath.exists():
                rel = fpath.relative_to(DOCS_DIR).as_posix()
                if rel not in seen:
                    label = (
                        entry.get("title")
                        if isinstance(entry, dict) and entry.get("title")
                        else _extract_doc_title(fpath, sdir.name)
                    )
                    items.append((rel, label, _doc_url_for(rel)))
                    seen.add(rel)

        for fpath in sorted(sdir.rglob("*.md")):
            # Skip markdown files belonging to a nested child section directory.
            rel_parents = fpath.relative_to(sdir).parents
            if any(p != Path(".") and (sdir / p) in section_dir_set for p in rel_parents):
                continue
            rel = fpath.relative_to(DOCS_DIR).as_posix()
            if rel in seen:
                continue
            label = _extract_doc_title(fpath, sdir.name)
            items.append((rel, label, _doc_url_for(rel)))
            seen.add(rel)

        if items:
            sections.append((section_title, nav_key, items, collapsible))

    return sections


DOC_SECTIONS = discover_doc_sections()

HOMEPAGE_FILES: list[dict[str, Any]] = [
    {
        "id": "http",
        "file": "server.jt",
        "cmd": "$ jolt run server.jt",
        "hi": 6,
        "code": """import { Http, Request, Response } from "std/http";
import { Json } from "std/json";

function handle(req: Request): Response {
  if (req.path === "/health") {
    const body = Json.stringify({ ok: true, service: "api" });
    return Response.json(body);
  }
  return Response.text("Not found", 404);
}

async function main(): Promise<Result<void, Error>> {
  const _srv = try await Http.serve({ port: 8080 }, handle);
  return Ok();
}""",
        "out": 'compiled server.jt in 41ms\nlistening on http://127.0.0.1:8080\nGET /health 200 {"ok":true,"service":"api"}',
        "metrics": [("102 KB", "Binary"), ("1.53 MB", "Peak RAM"), ("41 ms", "Compile")],
    },
    {
        "id": "async",
        "file": "workers.jt",
        "cmd": "$ jolt run workers.jt",
        "hi": 10,
        "code": """async function square(jobs: Channel<number>, out: Channel<number>) {
  while (true) {
    const n = await jobs.receive();
    if (n === null) break;
    await out.send(n * n);
  }
}

async function main() {
  const jobs = new Channel<number>(64);
  const out = new Channel<number>(64);
  const worker = spawn(square(jobs, out));
  await jobs.send(12);
  console.log(await out.receive());
  jobs.close();
  await worker;
}""",
        "out": "compiled workers.jt in 34ms\n144",
        "metrics": [("0.88 MB", "Peak RAM"), ("994K/s", "Pipeline ops"), ("34 ms", "Compile")],
    },
    {
        "id": "json",
        "file": "config.jt",
        "cmd": "$ jolt run config.jt",
        "hi": 10,
        "code": """import { Json } from "std/json";

type Config = {
  name: string;
  port: u16;
  tls: boolean;
};

function main(): Result<void, Error> {
  const raw = Json.stringify({ name: "api", port: 8080, tls: true });
  const cfg = try Json.parse<Config>(raw);
  console.log(`${cfg.name}:${cfg.port}`);
  return Ok();
}""",
        "out": "compiled config.jt in 29ms\napi:8080",
        "metrics": [("232 MB/s", "Throughput"), ("29 ms", "Compile"), ("90 KB", "Binary")],
    },
]

HOMEPAGE_BENCHES: list[dict[str, Any]] = [
    {
        "id": "api",
        "label": "API Service",
        "title": "Full API Service (JSON + HMAC + Gzip, req / sec, higher is better)",
        "callout": "18,260 req/s · Jolt std/* vs C (cJSON/zlib/OpenSSL), Rust (Tokio/Hyper), Go",
        "rows": [
            ("Jolt", 18260, "18,260 /s", True),
            ("C (gcc -O3)", 10677, "10,677 /s", False),
            ("Rust (Tokio)", 7961, "7,961 /s", False),
            ("Go 1.24", 2056, "2,056 /s", False),
        ],
    },
    {
        "id": "json",
        "label": "JSON",
        "title": "1M-Record JSON Roundtrip (MB / sec, higher is better)",
        "callout": "229 MB/s · Jolt std/json vs serde_json, cJSON, and encoding/json",
        "rows": [
            ("Jolt", 229.2, "229 MB/s", True),
            ("Rust (serde_json)", 156.0, "156 MB/s", False),
            ("C (cJSON)", 49.1, "49 MB/s", False),
            ("Go 1.24", 32.4, "32 MB/s", False),
        ],
    },
    {
        "id": "map",
        "label": "HashMap",
        "title": "HashMap 100K Insert + Lookup + Delete (ops / sec, higher is better)",
        "callout": "29.7M ops/s · built-in SwissTable Map vs Go, C, and Rust",
        "rows": [
            ("Jolt", 29.69, "29.7M /s", True),
            ("Go 1.24", 18.75, "18.7M /s", False),
            ("C (gcc -O3)", 13.21, "13.2M /s", False),
            ("Rust", 12.79, "12.8M /s", False),
        ],
    },
    {
        "id": "arena",
        "label": "Arena Burst",
        "title": "400K Scoped Bump Arena Slice Allocations (ops / sec, higher is better)",
        "callout": "8.03M ops/s · deterministic arena allocation alongside C and Rust",
        "rows": [
            ("Jolt", 8.03, "8.03M /s", True),
            ("C (gcc -O3)", 7.99, "7.99M /s", False),
            ("Rust", 7.56, "7.56M /s", False),
            ("Go 1.24", 1.95, "1.95M /s", False),
        ],
    },
    {
        "id": "memory",
        "label": "Memory",
        "title": "Peak Resident Memory under Concurrency (MB, lower is better)",
        "callout": "1.5 MB peak RSS · deterministic drops with no garbage collector",
        "rows": [
            ("Jolt", 1.46, "1.5 MB", True),
            ("Rust (Tokio)", 1.93, "1.9 MB", False),
            ("C (gcc -O3)", 3.00, "3.0 MB", False),
            ("Go 1.24", 9.28, "9.3 MB", False),
        ],
    },
]

HOMEPAGE_OWNERSHIP: list[dict[str, Any]] = [
    {
        "id": "borrow",
        "label": "Auto-borrow",
        "status_kind": "ok",
        "status_tag": "0 copies · 0 lifetime annotations",
        "status_msg": "`printName` only reads `u.name`, so Jolt lends `user` and frees it once at `}`.",
        "nodes": [
            ("const user = { name: \"Ada\" }", "owner: main", "owner"),
            ("printName(user)", "inferred borrow (read-only)", "borrow"),
            ("console.log(user.name)", "still valid in main", "ok"),
            ("}", "deterministic free · 0 GC pause", "free"),
        ],
        "code": """type User = { name: string };

function printName(u: User): void {
  console.log(u.name);
}

function main(): void {
  const user: User = { name: "Ada" };
  printName(user);
  console.log(user.name);
}""",
    },
    {
        "id": "move",
        "label": "Catch use-after-move",
        "status_kind": "err",
        "status_tag": "DOES NOT COMPILE",
        "status_msg": "`archive` stores `u` in a channel, so ownership moves on line 9 and line 10 is rejected at compile time.",
        "nodes": [
            ("const user = { name: \"Ada\" }", "owner: main", "owner"),
            ("archive(jobs, user)", "ownership moves into jobs", "move"),
            ("console.log(user.name)", "error: `user` was moved", "err"),
        ],
        "code": """function archive(jobs: Channel<User>, u: User): void {
  const _ = jobs.sendNow(u);
}

function main(): void {
  const jobs = new Channel<User>(4);
  const user: User = { name: "Ada" };
  archive(jobs, user);
  console.log(user.name); // error: `user` moved into `archive`
}""",
    },
    {
        "id": "rust",
        "label": "Compare Rust",
        "status_kind": "ok",
        "status_tag": "Same safety · cleaner signatures",
        "status_msg": "Views borrow without `<'a>` lifetime parameters — the compiler tracks the origin automatically.",
        "nodes": [
            ("Jolt", "function longest(a: string, b: string): string", "owner"),
            ("Rust", "fn longest<'a>(a: &'a str, b: &'a str) -> &'a str", "borrow"),
        ],
        "code": """// Jolt — zero lifetime annotations
function firstToken(line: string): string {
  const space = line.indexOf(" ");
  return space === null ? line : line.slice(line.start, space);
}

// Rust equivalent needs explicit lifetime wiring
// fn first_token<'a>(line: &'a str) -> &'a str { ... }""",
    },
]

HOMEPAGE_ERRORS: list[dict[str, Any]] = [
    {
        "id": "builtin",
        "label": "Built-in Error",
        "status_kind": "ok",
        "status_tag": "0 error imports",
        "status_msg": "Every stdlib error (`IoError`, `JsonError`, `HttpError`, ...) implements the built-in `Error` interface.",
        "code": """import { Fs } from "std/fs";
import { Json } from "std/json";

type Config = { host: string; port: u16 };

function loadConfig(path: string): Result<Config, Error> {
  const raw = try Fs.readText(path);
  const cfg = try Json.parse<Config>(raw);
  return Ok(cfg);
}""",
    },
    {
        "id": "catch",
        "label": "Fallback catch",
        "status_kind": "ok",
        "status_tag": "Unchecked errors rejected at compile time",
        "status_msg": "Handle failures inline with a fallback value, early-exit block, or arrow — no try/catch stack unwinding.",
        "code": """import { Fs } from "std/fs";

function main(): void {
  const raw = Fs.readText("app.conf") catch "port=8080";
  console.log(raw);

  Fs.remove("/tmp/stale.lock") catch {};
}""",
    },
    {
        "id": "isolate",
        "label": "Isolate crashes",
        "status_kind": "ok",
        "status_tag": "1 task crashes · server stays up",
        "status_msg": "`isolate` catches runtime bugs (overflow, panic, out-of-bounds) as `Err(CrashError)` and frees the task's memory.",
        "code": """async function handleRequest(id: number): Promise<void> {
  const res = await isolate(() => runHandler(id));
  if (!res.ok) {
    console.error(`request ${id} crashed: ${res.error.message}`);
  }
}""",
    },
]

HOMEPAGE_ASYNC: list[dict[str, Any]] = [
    {
        "id": "race",
        "label": "Race & cancel",
        "summary": "eu finished first at 28 ms · west & asia cancelled and cleaned up by 31 ms",
        "lanes": [
            ("east", "err", 42, "failed 18ms"),
            ("eu", "win", 56, "first · 28ms"),
            ("west", "cancel", 62, "cancelled · socket closed"),
            ("asia", "cancel", 62, "cancelled · socket closed"),
        ],
        "code": """import { Http } from "std/http";

async function fastestMirror(): Promise<Result<Response, Error>> {
  const res = try await Promise.race([
    Http.fetch("https://eu.example.com/data"),
    Http.fetch("https://west.example.com/data"),
    Http.fetch("https://asia.example.com/data"),
  ]);
  return Ok(res);
}""",
    },
    {
        "id": "timeout",
        "label": "Time.timeout",
        "summary": "deadline expired at 50 ms · slow task cancelled and resources disposed",
        "lanes": [
            ("deadline", "win", 50, "50ms limit"),
            ("query", "cancel", 52, "cancelled · conn closed"),
        ],
        "code": """import { Http } from "std/http";
import { Time } from "std/time";

async function fetchOrFallback(url: string): Promise<string> {
  const res = await Time.timeout(50, Http.fetch(url));
  if (!res.ok || !res.value.ok) return "cached";
  return res.value.value.body;
}""",
    },
    {
        "id": "channel",
        "label": "Channel pipeline",
        "summary": "bounded backpressure · ownership moves across cores with zero data races",
        "lanes": [
            ("producer", "win", 82, "moves jobs into Channel"),
            ("worker 1", "ok", 76, "core 1 · owns item"),
            ("worker 2", "ok", 78, "core 2 · owns item"),
        ],
        "code": """async function pipeline(items: string[]): Promise<void> {
  const jobs = new Channel<string>(64);
  const worker = spawn(async () => {
    for await (const item of jobs) processItem(item);
  });
  for (const item of items) await jobs.send(item);
  jobs.close();
  await worker;
}""",
    },
]

HOMEPAGE_STDLIB: list[dict[str, Any]] = [
    {
        "id": "http",
        "label": "std/http",
        "code": """import { Http, Response } from "std/http";

async function main(): Promise<Result<void, Error>> {
  const _srv = try await Http.serve({ port: 8080 }, () => Response.text("hello"));
  return Ok();
}""",
    },
    {
        "id": "json",
        "label": "std/json",
        "code": """import { Json } from "std/json";

type User = { id: u64; name: string };
const user = try Json.parse<User>(raw);
const encoded = Json.stringify(user);""",
    },
    {
        "id": "fs",
        "label": "std/fs",
        "code": """import { Fs } from "std/fs";
import { Path } from "std/path";

const file = Path.join("config", "app.json");
const text = try Fs.readText(file);""",
    },
    {
        "id": "crypto",
        "label": "std/crypto",
        "code": """import { Crypto, HmacSha256, Hex } from "std/crypto";
import { Utf8 } from "std/io";

const token = Crypto.uuid();
const mac = Hex.encode(HmacSha256.bytes(key, Utf8.encode(payload)));""",
    },
    {
        "id": "time",
        "label": "std/time",
        "code": """import { Time } from "std/time";

const start = Time.monotonicMs();
await Time.sleep(25);
console.log(`${Time.monotonicMs() - start}ms`);""",
    },
    {
        "id": "regex",
        "label": "std/regex",
        "code": """import { RegExp } from "std/regex";

const re = try RegExp.compile("([a-z]+)=([0-9]+)");
const hit = re.match("port=8080");""",
    },
]

JOLT_KEYWORDS = {
    "import", "export", "from", "as", "type", "interface", "class", "enum",
    "function", "const", "let", "mut", "return", "if", "else", "for", "of",
    "in", "while", "break", "continue", "switch", "case", "default", "match",
    "new", "this", "public", "private", "static", "readonly", "extends",
    "implements", "async", "await", "try", "catch", "unsafe", "true", "false",
    "null", "void", "typeof", "spawn", "isolate", "extern",
}

JOLT_TYPES = {
    "string", "number", "boolean", "i8", "i16", "i32", "i64", "isize",
    "u8", "u16", "u32", "u64", "usize", "f32", "f64", "char", "Bytes",
    "Result", "Ok", "Err", "Error", "Promise", "Channel", "Shared", "Map", "Set",
    "View", "Array", "Pointer", "Atomic", "Arena", "Copy", "TaskGroup",
}

SH_KEYWORDS = {"curl", "bash", "powershell", "jolt", "git", "make", "cd", "export"}


def read_version() -> str:
    version_file = ROOT / "VERSION"
    if version_file.exists():
        v = version_file.read_text(encoding="utf-8").strip()
        if v:
            return v
    main_jt = ROOT / "compiler" / "cli" / "main.jt"
    if main_jt.exists():
        m = re.search(r'const\s+VERSION\s*=\s*"([^"]+)"', main_jt.read_text(encoding="utf-8"))
        if m:
            return m.group(1)
    return "0.0.0"


def slugify(text: str) -> str:
    plain = re.sub(r"<[^>]+>", "", text)
    plain = html.unescape(plain).lower()
    slug = re.sub(r"[^a-z0-9]+", "-", plain).strip("-")
    return slug or "section"


def base_prefix(out_rel: str) -> str:
    depth = out_rel.count("/")
    return "./" if depth == 0 else "../" * depth


def highlight_code(code: str, lang: str) -> str:
    lang_norm = (lang or "").strip().lower()
    if lang_norm in ("ts", "jt", "jolt", "js", "typescript", "javascript", "c", "rust"):
        token_re = re.compile(
            r"(?P<cmt>//[^\n]*|/\*[\s\S]*?\*/)"
            r"|(?P<str>`(?:\\.|[^`\\])*`|\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*')"
            r"|(?P<attr>@[A-Za-z_][A-Za-z0-9_]*)"
            r"|(?P<num>\b0x[0-9a-fA-F_]+\b|\b\d+(?:\.\d+)?\b)"
            r"|(?P<ident>\b[A-Za-z_][A-Za-z0-9_]*\b)"
        )
        out: list[str] = []
        pos = 0
        for m in token_re.finditer(code):
            if m.start() > pos:
                out.append(html.escape(code[pos : m.start()]))
            kind = m.lastgroup
            val = html.escape(m.group(0))
            if kind == "cmt":
                out.append(f'<span class="tok-cmt">{val}</span>')
            elif kind == "str":
                out.append(f'<span class="tok-str">{val}</span>')
            elif kind == "attr":
                out.append(f'<span class="tok-attr">{val}</span>')
            elif kind == "num":
                out.append(f'<span class="tok-num">{val}</span>')
            elif kind == "ident":
                raw = m.group(0)
                if raw in JOLT_KEYWORDS:
                    out.append(f'<span class="tok-kw">{val}</span>')
                elif raw in JOLT_TYPES or (raw[0].isupper() and any(c.islower() for c in raw)):
                    out.append(f'<span class="tok-type">{val}</span>')
                else:
                    out.append(val)
            pos = m.end()
        if pos < len(code):
            out.append(html.escape(code[pos:]))
        return "".join(out)

    if lang_norm in ("bash", "sh", "shell", "zsh", "powershell", "ps1"):
        token_re = re.compile(
            r"(?P<cmt>#[^\n]*)"
            r"|(?P<str>\"(?:\\.|[^\"\\])*\"|'[^']*')"
            r"|(?P<flag>(?<!\w)--?[A-Za-z0-9][A-Za-z0-9_-]*)"
            r"|(?P<ident>\b[A-Za-z_][A-Za-z0-9_-]*\b)"
        )
        out = []
        pos = 0
        for m in token_re.finditer(code):
            if m.start() > pos:
                out.append(html.escape(code[pos : m.start()]))
            kind = m.lastgroup
            val = html.escape(m.group(0))
            if kind == "cmt":
                out.append(f'<span class="tok-cmt">{val}</span>')
            elif kind == "str":
                out.append(f'<span class="tok-str">{val}</span>')
            elif kind == "flag":
                out.append(f'<span class="tok-type">{val}</span>')
            elif kind == "ident" and m.group(0) in SH_KEYWORDS:
                out.append(f'<span class="tok-kw">{val}</span>')
            else:
                out.append(val)
            pos = m.end()
        if pos < len(code):
            out.append(html.escape(code[pos:]))
        return "".join(out)

    if lang_norm == "json":
        token_re = re.compile(
            r"(?P<key>\"(?:\\.|[^\"\\])*\"\s*:)"
            r"|(?P<str>\"(?:\\.|[^\"\\])*\")"
            r"|(?P<num>-?\b\d+(?:\.\d+)?\b)"
            r"|(?P<kw>\b(?:true|false|null)\b)"
        )
        out = []
        pos = 0
        for m in token_re.finditer(code):
            if m.start() > pos:
                out.append(html.escape(code[pos : m.start()]))
            kind = m.lastgroup
            val = html.escape(m.group(0))
            if kind == "key":
                out.append(f'<span class="tok-type">{val}</span>')
            elif kind == "str":
                out.append(f'<span class="tok-str">{val}</span>')
            elif kind == "num":
                out.append(f'<span class="tok-num">{val}</span>')
            elif kind == "kw":
                out.append(f'<span class="tok-kw">{val}</span>')
            pos = m.end()
        if pos < len(code):
            out.append(html.escape(code[pos:]))
        return "".join(out)

    return html.escape(code)


def build_doc_url_map() -> dict[str, str]:
    mapping: dict[str, str] = {}
    for _, _, items, _ in DOC_SECTIONS:
        for src_rel, _, url_path in items:
            mapping[src_rel] = url_path
    return mapping


DOC_URL_MAP = build_doc_url_map()


def rewrite_link(href: str, src_rel: str | None, base: str) -> str:
    if href.startswith(("http://", "https://", "mailto:", "#")):
        return href
    path_part, sep, frag = href.partition("#")
    anchor = f"#{frag}" if sep else ""
    if not path_part:
        return anchor

    if src_rel is None and path_part.startswith("docs/") and path_part.endswith(".md"):
        doc_key = path_part[len("docs/"):]
        if doc_key in DOC_URL_MAP:
            return base + DOC_URL_MAP[doc_key] + anchor

    if src_rel is not None:
        src_dir = Path("docs") / Path(src_rel).parent
        resolved = Path(os.path.normpath((src_dir / path_part).as_posix())).as_posix()
        if resolved.startswith("docs/") and resolved.endswith(".md"):
            doc_key = resolved[len("docs/"):]
            if doc_key in DOC_URL_MAP:
                return base + DOC_URL_MAP[doc_key] + anchor
        if not resolved.startswith(".."):
            kind = "tree" if (ROOT / resolved).is_dir() else "blob"
            return f"{REPO_URL}/{kind}/main/{resolved}{anchor}"

    if path_part.startswith(("examples/", "compiler/", "lib/", "scripts/", "editors/")):
        kind = "tree" if (ROOT / path_part).is_dir() else "blob"
        return f"{REPO_URL}/{kind}/main/{path_part}{anchor}"

    return href


def render_inline(text: str, src_rel: str | None, base: str) -> str:
    placeholders: list[str] = []

    def stash(snippet: str) -> str:
        idx = len(placeholders)
        placeholders.append(snippet)
        return f"\x00PH{idx}\x00"

    def repl_code(m: re.Match[str]) -> str:
        return stash(f"<code>{html.escape(m.group(1))}</code>")

    text = re.sub(r"`([^`]+)`", repl_code, text)

    def repl_link(m: re.Match[str]) -> str:
        label = render_inline_formatting(m.group(1))
        href = rewrite_link(m.group(2).strip(), src_rel, base)
        extra = ' target="_blank" rel="noopener noreferrer"' if href.startswith("http") else ""
        return stash(f'<a href="{html.escape(href, quote=True)}"{extra}>{label}</a>')

    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", repl_link, text)
    text = render_inline_formatting(text)

    for idx in range(len(placeholders) - 1, -1, -1):
        text = text.replace(f"\x00PH{idx}\x00", placeholders[idx])
    return text


def render_inline_formatting(text: str) -> str:
    escaped = html.escape(text)
    escaped = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"__([^_]+)__", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"(?<!\*)\*([^*]+)\*(?!\*)", r"<em>\1</em>", escaped)
    escaped = re.sub(r"~~([^~]+)~~", r"<del>\1</del>", escaped)
    return escaped


def parse_table_row(line: str) -> list[str]:
    stripped = line.strip()
    if stripped.startswith("|"):
        stripped = stripped[1:]
    if stripped.endswith("|"):
        stripped = stripped[:-1]
    cells: list[str] = []
    cur: list[str] = []
    in_code = False
    i = 0
    while i < len(stripped):
        ch = stripped[i]
        if ch == "`":
            in_code = not in_code
            cur.append(ch)
        elif ch == "\\" and i + 1 < len(stripped) and stripped[i + 1] == "|":
            cur.append("|")
            i += 1
        elif ch == "|" and not in_code:
            cells.append("".join(cur).strip())
            cur = []
        else:
            cur.append(ch)
        i += 1
    cells.append("".join(cur).strip())
    return cells


def is_table_sep(line: str) -> bool:
    s = line.strip()
    if "|" not in s:
        return False
    cells = parse_table_row(s)
    return bool(cells) and all(re.fullmatch(r":?-{3,}:?", c) for c in cells)


def markdown_to_html(
    md: str,
    src_rel: str | None,
    base: str,
    strip_nav_bar: bool = False,
) -> tuple[str, str, list[tuple[int, str, str]], str]:
    lines = md.splitlines()
    if strip_nav_bar:
        while lines and not lines[0].strip():
            lines = lines[1:]
        if lines and re.match(r"^\[[^\]]+\]\([^)]+\)", lines[0].strip()) and (
            "·" in lines[0] or lines[0].strip().startswith("[←")
        ):
            lines = lines[1:]
            while lines and not lines[0].strip():
                lines = lines[1:]

    out: list[str] = []
    toc: list[tuple[int, str, str]] = []
    used_ids: dict[str, int] = {}
    first_h1 = ""
    excerpt = ""

    i = 0
    n = len(lines)
    while i < n:
        line = lines[i]
        stripped = line.strip()

        if not stripped:
            i += 1
            continue

        if stripped.startswith("```"):
            lang = stripped[3:].strip().split()[0] if len(stripped) > 3 else ""
            code_lines: list[str] = []
            i += 1
            while i < n and not lines[i].strip().startswith("```"):
                code_lines.append(lines[i])
                i += 1
            if i < n:
                i += 1
            raw_code = "\n".join(code_lines)
            highlighted = highlight_code(raw_code, lang)
            label = html.escape(lang or "text")
            out.append(
                f'<div class="code-block">'
                f'<div class="code-block-head"><span>{label}</span>'
                f'<button type="button" class="copy-btn">Copy</button></div>'
                f"<pre><code>{highlighted}</code></pre></div>"
            )
            continue

        heading_m = re.match(r"^(#{1,4})\s+(.*)$", stripped)
        if heading_m:
            level = len(heading_m.group(1))
            raw_heading = heading_m.group(2).strip()
            rendered = render_inline(raw_heading, src_rel, base)
            plain = html.unescape(re.sub(r"<[^>]+>", "", rendered))
            if level == 1 and not first_h1:
                first_h1 = plain
            slug = slugify(plain)
            if slug in used_ids:
                used_ids[slug] += 1
                slug = f"{slug}-{used_ids[slug]}"
            else:
                used_ids[slug] = 1
            if level in (2, 3):
                toc.append((level, slug, plain))
            anchor = f'<a class="heading-anchor" href="#{slug}" aria-label="Link to section">#</a>' if level >= 2 else ""
            out.append(f'<h{level} id="{slug}">{rendered}{anchor}</h{level}>')
            i += 1
            continue

        if re.fullmatch(r"(?:-{3,}|\*{3,}|_{3,})", stripped):
            out.append("<hr>")
            i += 1
            continue

        if i + 1 < n and "|" in line and is_table_sep(lines[i + 1]):
            headers = parse_table_row(line)
            i += 2
            rows: list[list[str]] = []
            while i < n and lines[i].strip() and "|" in lines[i]:
                rows.append(parse_table_row(lines[i]))
                i += 1
            thead = "".join(f"<th>{render_inline(c, src_rel, base)}</th>" for c in headers)
            tbody_rows = []
            for row in rows:
                padded = row + [""] * max(0, len(headers) - len(row))
                tds = "".join(f"<td>{render_inline(c, src_rel, base)}</td>" for c in padded[: len(headers)])
                tbody_rows.append(f"<tr>{tds}</tr>")
            out.append(f'<div class="table-wrap"><table><thead><tr>{thead}</tr></thead><tbody>{"".join(tbody_rows)}</tbody></table></div>')
            continue

        if stripped.startswith(">"):
            bq_lines: list[str] = []
            while i < n and lines[i].strip().startswith(">"):
                bq_lines.append(re.sub(r"^>\s?", "", lines[i].strip()))
                i += 1
            inner_html, _, _, _ = markdown_to_html("\n".join(bq_lines), src_rel, base)
            out.append(f"<blockquote>{inner_html}</blockquote>")
            continue

        if re.match(r"^[-*+]\s+", stripped) or re.match(r"^\d+\.\s+", stripped):
            ordered = bool(re.match(r"^\d+\.\s+", stripped))
            tag = "ol" if ordered else "ul"
            pat = r"^\d+\.\s+" if ordered else r"^[-*+]\s+"
            items: list[str] = []
            while i < n:
                s = lines[i].strip()
                if re.match(pat, s):
                    item_parts = [re.sub(pat, "", s)]
                    i += 1
                    while i < n and lines[i].startswith(("  ", "\t")) and not re.match(pat, lines[i].strip()):
                        item_parts.append(lines[i].strip())
                        i += 1
                    items.append(f"<li>{render_inline(' '.join(item_parts), src_rel, base)}</li>")
                else:
                    break
            out.append(f"<{tag}>{''.join(items)}</{tag}>")
            continue

        para_lines: list[str] = [stripped]
        i += 1
        while i < n:
            nxt = lines[i].strip()
            if (
                not nxt
                or nxt.startswith(("```", "#", ">"))
                or re.fullmatch(r"(?:-{3,}|\*{3,}|_{3,})", nxt)
                or re.match(r"^[-*+]\s+", nxt)
                or re.match(r"^\d+\.\s+", nxt)
                or (i + 1 < n and "|" in lines[i] and is_table_sep(lines[i + 1]))
            ):
                break
            para_lines.append(nxt)
            i += 1
        para_text = " ".join(para_lines)
        rendered_p = render_inline(para_text, src_rel, base)
        if not excerpt:
            plain_p = html.unescape(re.sub(r"<[^>]+>", "", rendered_p))
            excerpt = plain_p[:155].rstrip() + ("..." if len(plain_p) > 155 else "")
        out.append(f"<p>{rendered_p}</p>")

    return "\n".join(out), first_h1, toc, excerpt


def brand_svg() -> str:
    return (
        '<svg width="24" height="24" viewBox="0 0 128 128" fill="none" aria-hidden="true">'
        '<defs>'
        '<linearGradient id="jNavTop" x1="20" y1="16" x2="108" y2="112" gradientUnits="userSpaceOnUse">'
        '<stop offset="0%" stop-color="var(--accent)"/>'
        '<stop offset="100%" stop-color="var(--accent-2)"/>'
        "</linearGradient>"
        '<linearGradient id="jNavBot" x1="24" y1="68" x2="100" y2="114" gradientUnits="userSpaceOnUse">'
        '<stop offset="0%" stop-color="#f05336"/>'
        '<stop offset="100%" stop-color="var(--accent)"/>'
        "</linearGradient>"
        "</defs>"
        '<path d="M52 22h48l-10 22H74v26L52 84V22z" fill="url(#jNavTop)"/>'
        '<path d="M96 58v26c0 15.5-12.5 28-28 28H48c-13.5 0-24-10.5-24-24v-4h24v2c0 3.3 2.7 6 6 6h12c4.4 0 8-3.6 8-8V72l22-14z" fill="url(#jNavBot)"/>'
        "</svg>"
    )


def render_footer(base: str, version: str, *, docs: bool = False) -> str:
    links = f"""      <div class="footer-links">
        <a href="{base}docs/">Docs</a>
        <a href="{base}docs/reference/std/">Stdlib</a>
        <a href="{base}benchmarks/">Benchmarks</a>
        <a href="{base}changelog/">Changelog</a>
        <a href="{REPO_URL}" target="_blank" rel="noopener noreferrer">GitHub ↗</a>
      </div>"""
    if docs:
        return f"""<footer class="docs-footer">
        <div class="footer-meta">Jolt v{html.escape(version)} · MIT License</div>
{links}
      </footer>"""
    return f"""  <footer class="site-footer">
    <div class="container footer-inner">
      <div class="footer-meta">Jolt v{html.escape(version)} · MIT License</div>
{links}
    </div>
  </footer>"""


def render_shell(
    *,
    title: str,
    description: str,
    base: str,
    version: str,
    active_nav: str,
    body_html: str,
    has_sidebar: bool = False,
    page_class: str = "",
    include_footer: bool = True,
    extra_scripts: str = "",
) -> str:
    def nav_cls(key: str) -> str:
        return ' class="active"' if active_nav == key else ""

    mobile_btn = (
        '<button type="button" id="mobile-menu-btn" class="icon-btn mobile-menu-btn" aria-label="Toggle navigation">'
        '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">'
        '<path d="M4 7h16M4 12h16M4 17h16"/></svg></button>'
        if has_sidebar
        else ""
    )
    cls_attr = f' class="{html.escape(page_class, quote=True)}"' if page_class else ""
    footer_html = f"\n{render_footer(base, version)}\n" if include_footer else ""

    return f"""<!DOCTYPE html>
<html lang="en" data-theme="dark" data-base="{base}"{cls_attr}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{html.escape(title)}</title>
  <meta name="description" content="{html.escape(description)}">
  <link rel="icon" type="image/svg+xml" href="{base}assets/favicon.svg">
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;500;600;700&family=IBM+Plex+Sans:wght@400;500;600;700&display=swap" rel="stylesheet">
  <link rel="stylesheet" href="{base}assets/styles.css?v={_asset_ver("styles.css")}">
</head>
<body{cls_attr}>
  <header class="site-header">
    <div class="container nav-inner">
      <div class="nav-left">
        {mobile_btn}
        <a class="brand" href="{base}">
          {brand_svg()}
          <span>Jolt</span>
          <span class="brand-version">v{html.escape(version)}</span>
        </a>
        <nav class="nav-links" aria-label="Primary">
          <a href="{base}docs/"{nav_cls("docs")}>Docs</a>
          <a href="{base}benchmarks/"{nav_cls("benchmarks")}>Benchmarks</a>
          <a href="{base}changelog/"{nav_cls("changelog")}>Changelog</a>
          <a href="{REPO_URL}/discussions" target="_blank" rel="noopener noreferrer">Discussions</a>
        </nav>
      </div>
      <div class="nav-right">
        <button type="button" id="search-trigger" class="search-trigger" aria-label="Search documentation">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>
          </svg>
          <span>Search</span>
          <kbd id="search-kbd">⌘K</kbd>
        </button>
        <a class="icon-btn" href="{REPO_URL}" target="_blank" rel="noopener noreferrer" aria-label="Jolt on GitHub">
          <svg width="17" height="17" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
            <path d="M12 2C6.48 2 2 6.58 2 12.26c0 4.54 2.87 8.39 6.84 9.75.5.09.68-.22.68-.49 0-.24-.01-.88-.01-1.72-2.78.62-3.37-1.37-3.37-1.37-.45-1.18-1.11-1.5-1.11-1.5-.91-.64.07-.63.07-.63 1 .07 1.53 1.06 1.53 1.06.89 1.57 2.34 1.12 2.91.86.09-.66.35-1.12.63-1.38-2.22-.26-4.55-1.14-4.55-5.08 0-1.12.39-2.04 1.03-2.76-.1-.26-.45-1.3.1-2.71 0 0 .84-.28 2.75 1.05A9.38 9.38 0 0112 6.84c.85 0 1.71.12 2.51.35 1.91-1.33 2.75-1.05 2.75-1.05.55 1.41.2 2.45.1 2.71.64.72 1.03 1.64 1.03 2.76 0 3.95-2.34 4.82-4.57 5.07.36.32.68.94.68 1.9 0 1.37-.01 2.48-.01 2.82 0 .27.18.59.69.49A10.27 10.27 0 0022 12.26C22 6.58 17.52 2 12 2z"/>
          </svg>
        </a>
        <button type="button" id="theme-toggle" class="icon-btn" aria-label="Toggle color theme">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            <circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/>
          </svg>
        </button>
      </div>
    </div>
  </header>

  {body_html}
{footer_html}
  <div id="search-backdrop" class="search-backdrop" role="dialog" aria-modal="true" aria-label="Search documentation">
    <div class="search-dialog">
      <div class="search-input-wrap">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
          <circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>
        </svg>
        <input id="search-input" class="search-input" type="text" placeholder="Search Jolt docs, stdlib modules, guides..." autocomplete="off">
        <button type="button" id="search-close" class="search-esc" aria-label="Close search">Esc</button>
      </div>
      <div id="search-results" class="search-results"></div>
    </div>
  </div>

  <script defer src="{base}assets/search-index.js"></script>
  {extra_scripts}<script defer src="{base}assets/app.js?v={_asset_ver("app.js")}"></script>
</body>
</html>
"""


def render_editor_panel(entry: dict[str, Any], active: bool) -> str:
    highlighted = highlight_code(entry["code"], "jolt").splitlines()
    hi_idx = entry["hi"]
    lines_html = "".join(
        f'<div class="code-line{" hi" if i == hi_idx else ""}">'
        f'<span class="ln">{i + 1}</span><span>{line or " "}</span></div>'
        for i, line in enumerate(highlighted)
    )
    metrics_attr = "|".join(f"{v}::{k}" for v, k in entry["metrics"])
    display = "block" if active else "none"
    return (
        f'<div data-file-panel="{entry["id"]}" style="display:{display}" '
        f'data-file="{html.escape(entry["file"], quote=True)}" '
        f'data-cmd="{html.escape(entry["cmd"], quote=True)}" '
        f'data-out="{html.escape(entry["out"], quote=True)}" '
        f'data-metrics="{html.escape(metrics_attr, quote=True)}">'
        f"{lines_html}</div>"
    )


def render_kinetic_bench(entry: dict[str, Any], active: bool) -> str:
    rows = entry["rows"]
    max_val = max(r[1] for r in rows)
    bars_html = "".join(
        f'<div class="k-row{" jolt" if is_jolt else ""}">'
        f'<div class="k-lang">{html.escape(lang)}</div>'
        f'<div class="k-track"><div class="k-fill" style="width:{max(6.0, (val / max_val) * 100.0):.1f}%"></div></div>'
        f'<div class="k-val">{html.escape(label)}</div>'
        f"</div>"
        for lang, val, label, is_jolt in rows
    )
    display = "block" if active else "none"
    return (
        f'<div data-bench-view="{entry["id"]}" style="display:{display}">'
        f'<div class="bench-top">'
        f'<div class="bench-headline">{html.escape(entry["title"])}</div>'
        f'<div class="bench-callout">{html.escape(entry["callout"])}</div>'
        f"</div>"
        f'<div class="k-bars">{bars_html}</div>'
        f"</div>"
    )


def render_demo_msg(text: str) -> str:
    parts = re.split(r"`([^`]+)`", text)
    out: list[str] = []
    for i, part in enumerate(parts):
        if i % 2 == 1:
            out.append(f"<code>{html.escape(part)}</code>")
        else:
            out.append(html.escape(part))
    return "".join(out)


def render_ownership_view(entry: dict[str, Any], active: bool) -> str:
    nodes_html = "".join(
        f'<div class="trace-step is-{kind}">'
        f'<code class="trace-code">{html.escape(code_txt)}</code>'
        f'<span class="trace-note">{html.escape(note_txt)}</span>'
        f"</div>"
        for code_txt, note_txt, kind in entry["nodes"]
    )
    code_html = highlight_code(entry["code"], "jolt")
    display = "block" if active else "none"
    return (
        f'<div data-own-view="{entry["id"]}" style="display:{display}">'
        f'<div class="demo-bar">'
        f'<span class="demo-tag is-{entry["status_kind"]}">{html.escape(entry["status_tag"])}</span>'
        f'<span class="demo-msg">{render_demo_msg(entry["status_msg"])}</span>'
        f"</div>"
        f'<div class="trace-list">{nodes_html}</div>'
        f'<pre class="flat-code"><code>{code_html}</code></pre>'
        f"</div>"
    )


def render_error_view(entry: dict[str, Any], active: bool) -> str:
    code_html = highlight_code(entry["code"], "jolt")
    display = "block" if active else "none"
    return (
        f'<div data-err-view="{entry["id"]}" style="display:{display}">'
        f'<div class="demo-bar">'
        f'<span class="demo-tag is-{entry["status_kind"]}">{html.escape(entry["status_tag"])}</span>'
        f'<span class="demo-msg">{render_demo_msg(entry["status_msg"])}</span>'
        f"</div>"
        f'<pre class="flat-code"><code>{code_html}</code></pre>'
        f"</div>"
    )


def render_async_view(entry: dict[str, Any], active: bool) -> str:
    lanes_html = "".join(
        f'<div class="lane-row">'
        f'<span class="lane-name">{html.escape(name)}</span>'
        f'<div class="lane-track"><div class="lane-bar is-{state}" style="--w:{pct}%"></div></div>'
        f'<span class="lane-status is-{state}">{html.escape(status)}</span>'
        f"</div>"
        for name, state, pct, status in entry["lanes"]
    )
    code_html = highlight_code(entry["code"], "jolt")
    display = "block" if active else "none"
    return (
        f'<div data-async-view="{entry["id"]}" style="display:{display}">'
        f'<div class="timeline-box">'
        f'<div class="timeline-head">'
        f'<span class="timeline-summary">{html.escape(entry["summary"])}</span>'
        f'<button type="button" class="replay-btn" data-replay-async>Replay</button>'
        f"</div>"
        f'<div class="lane-list">{lanes_html}</div>'
        f"</div>"
        f'<pre class="flat-code"><code>{code_html}</code></pre>'
        f"</div>"
    )


def render_stdlib_view(entry: dict[str, Any], active: bool) -> str:
    code_html = highlight_code(entry["code"], "jolt")
    display = "block" if active else "none"
    return (
        f'<div data-std-view="{entry["id"]}" style="display:{display}">'
        f'<pre class="flat-code"><code>{code_html}</code></pre>'
        f"</div>"
    )


def build_homepage(version: str) -> str:
    install_unix = "curl -fsSL https://raw.githubusercontent.com/WRTH-HQ/jolt/main/scripts/install.sh | bash"

    file_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-file-tab="{f["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(f["file"])}</button>'
        for i, f in enumerate(HOMEPAGE_FILES)
    )
    file_panels_html = "".join(
        render_editor_panel(f, active=(i == 0)) for i, f in enumerate(HOMEPAGE_FILES)
    )
    first_file = HOMEPAGE_FILES[0]
    first_metrics_html = "".join(
        f'<div class="tm"><span class="tm-v">{html.escape(v)}</span><span class="tm-k">{html.escape(k)}</span></div>'
        for v, k in first_file["metrics"]
    )

    bench_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-bench-tab="{b["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(b["label"])}</button>'
        for i, b in enumerate(HOMEPAGE_BENCHES)
    )
    bench_views_html = "".join(
        render_kinetic_bench(b, active=(i == 0)) for i, b in enumerate(HOMEPAGE_BENCHES)
    )

    own_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-own-tab="{o["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(o["label"])}</button>'
        for i, o in enumerate(HOMEPAGE_OWNERSHIP)
    )
    own_views_html = "".join(
        render_ownership_view(o, active=(i == 0)) for i, o in enumerate(HOMEPAGE_OWNERSHIP)
    )

    err_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-err-tab="{e["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(e["label"])}</button>'
        for i, e in enumerate(HOMEPAGE_ERRORS)
    )
    err_views_html = "".join(
        render_error_view(e, active=(i == 0)) for i, e in enumerate(HOMEPAGE_ERRORS)
    )

    async_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-async-tab="{a["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(a["label"])}</button>'
        for i, a in enumerate(HOMEPAGE_ASYNC)
    )
    async_views_html = "".join(
        render_async_view(a, active=(i == 0)) for i, a in enumerate(HOMEPAGE_ASYNC)
    )

    std_tabs_html = "".join(
        f'<button type="button" class="line-tab" role="tab" data-std-tab="{s["id"]}" '
        f'aria-selected="{"true" if i == 0 else "false"}">{html.escape(s["label"])}</button>'
        for i, s in enumerate(HOMEPAGE_STDLIB)
    )
    std_views_html = "".join(
        render_stdlib_view(s, active=(i == 0)) for i, s in enumerate(HOMEPAGE_STDLIB)
    )

    body = f"""
  <main class="home-main">
    <section class="hero" id="top">
      <div class="container hero-minimal">
        <h1 class="hero-h1"><span class="hero-line">TypeScript syntax.</span><span class="hero-line">Native speed.</span></h1>
        <p class="hero-lead">A fast native language you already know how to read. Within reach of C, with compiler-inferred ownership — no garbage collector, no lifetime annotations, one binary.</p>

        <div class="install-flat">
          <div class="line-tabs" role="tablist" aria-label="Install method">
            <button type="button" class="line-tab" role="tab" data-install-tab="unix" aria-selected="true">macOS / Linux</button>
            <button type="button" class="line-tab" role="tab" data-install-tab="windows" aria-selected="false">Windows</button>
            <button type="button" class="line-tab" role="tab" data-install-tab="agent" aria-selected="false">Agent</button>
          </div>
          <div class="install-bar">
            <p class="install-line"><span id="install-prompt" class="prompt">$</span><code id="install-command" data-raw="{html.escape(install_unix, quote=True)}">{html.escape(install_unix)}</code></p>
            <button type="button" class="copy-ghost" data-copy-target="install-command">Copy</button>
          </div>
        </div>

        <div class="hero-actions">
          <a class="cta-primary" href="docs/tutorials/01-first-program/">Get Started →</a>
          <a class="cta-link" href="benchmarks/">Benchmarks</a>
          <a class="cta-link" href="changelog/">Changelog</a>
          <a class="cta-link" href="{REPO_URL}" target="_blank" rel="noopener noreferrer">GitHub ↗</a>
        </div>
      </div>
    </section>

    <section class="band" id="speed">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">01 / SPEED</div>
          <h2 class="band-h2">Fast out of the box.</h2>
          <p class="band-copy">Compiles straight to native machine code with zero garbage collection and a tiny memory footprint.</p>
          <a class="band-link" href="benchmarks/">Full 23-workload report (wins &amp; losses) →</a>
        </div>
        <div class="band-right">
          <div class="line-tabs" role="tablist" aria-label="Benchmark workloads">
            {bench_tabs_html}
          </div>
          <div class="band-surface">
            {bench_views_html}
            <div class="band-note">3-run medians across 23 workloads (Jolt leads 7/23; C leads the advanced tier) · Jolt vs C, Rust, and Go</div>
          </div>
        </div>
      </div>
    </section>

    <section class="band" id="code">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">02 / SYNTAX</div>
          <h2 class="band-h2">Reads like TypeScript. Ships native.</h2>
          <p class="band-copy">No virtual machine, no bundler, no runtime download. Write familiar code and compile straight to machine code.</p>
          <a class="band-link" href="docs/tutorials/02-data-and-control-flow/">Language tutorials →</a>
        </div>
        <div class="band-right">
          <div class="line-tabs-row">
            <div class="line-tabs" role="tablist" aria-label="Example files">
              {file_tabs_html}
            </div>
            <button type="button" class="run-btn" id="run-btn">▶ Run</button>
          </div>
          <div class="editor-flat">
            <div class="editor-split">
              <div class="code-area">{file_panels_html}</div>
              <div class="term-area is-collapsed" id="term-area">
                <div>
                  <div class="term-head">
                    <span id="term-cmd">{html.escape(first_file["cmd"])}</span>
                    <span class="term-status" id="term-status" data-state="idle">idle</span>
                  </div>
                  <div class="term-out is-idle" id="term-out">Press Run to execute {html.escape(first_file["file"])}<span class="term-cursor" aria-hidden="true"></span></div>
                </div>
                <div class="term-metrics is-hidden" id="term-metrics">{first_metrics_html}</div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>

    <section class="band" id="ownership">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">03 / OWNERSHIP</div>
          <h2 class="band-h2">No lifetime annotations.</h2>
          <p class="band-copy">Every value has one owner and frees deterministically when its scope ends. Borrows are inferred automatically—no <code>&lt;'a&gt;</code> wiring and no GC pauses.</p>
          <a class="band-link" href="docs/explanation/memory-and-ownership/">Ownership rules →</a>
        </div>
        <div class="band-right">
          <div class="line-tabs" role="tablist" aria-label="Ownership examples">
            {own_tabs_html}
          </div>
          <div class="band-surface is-tight">
            {own_views_html}
          </div>
        </div>
      </div>
    </section>

    <section class="band" id="errors">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">04 / ERRORS</div>
          <h2 class="band-h2">Errors are values.</h2>
          <p class="band-copy">No hidden exceptions. Compose fallible calls across modules with <code>Result&lt;T, Error&gt;</code>, handle failures inline with <code>catch</code>, and isolate bugs per task.</p>
          <a class="band-link" href="docs/explanation/errors-and-safety/">Error handling →</a>
        </div>
        <div class="band-right">
          <div class="line-tabs" role="tablist" aria-label="Error handling examples">
            {err_tabs_html}
          </div>
          <div class="band-surface is-tight">
            {err_views_html}
          </div>
        </div>
      </div>
    </section>

    <section class="band" id="async">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">05 / CONCURRENCY</div>
          <h2 class="band-h2">Multi-core async with cleanup.</h2>
          <p class="band-copy">Stackless tasks run across all CPU cores with compile-time data-race checks. Dropping a race or timeout cancels losers and runs cleanup before returning.</p>
          <a class="band-link" href="docs/explanation/concurrency-model/">Concurrency model →</a>
        </div>
        <div class="band-right">
          <div class="line-tabs" role="tablist" aria-label="Concurrency examples">
            {async_tabs_html}
          </div>
          <div class="band-surface is-tight">
            {async_views_html}
          </div>
        </div>
      </div>
    </section>

    <section class="band" id="toolchain">
      <div class="container band-grid">
        <div class="band-left">
          <div class="band-kicker">06 / TOOLCHAIN</div>
          <h2 class="band-h2">One binary. 20 modules.</h2>
          <p class="band-copy">Compiler, package manager, formatter, test runner, and LSP ship in one self-hosted executable—alongside a consistent <code>Noun.verb</code> standard library.</p>
          <div class="band-links-col">
            <a class="band-link" href="docs/reference/std/">Standard library →</a>
            <a class="band-link" href="docs/reference/cli-and-manifest/">CLI reference →</a>
            <a class="band-link" href="docs/how-to/cross-compile-and-c-ffi/">Cross-compilation →</a>
          </div>
        </div>
        <div class="band-right">
          <div class="line-tabs" role="tablist" aria-label="Standard library modules">
            {std_tabs_html}
          </div>
          <div class="band-surface is-tight">
            {std_views_html}
          </div>

          <div class="sub-block">
            <div class="line-tabs" role="tablist" aria-label="CLI commands">
              <button type="button" class="line-tab" role="tab" data-cli="build" aria-selected="true">jolt build</button>
              <button type="button" class="line-tab" role="tab" data-cli="test" aria-selected="false">jolt test</button>
              <button type="button" class="line-tab" role="tab" data-cli="fmt" aria-selected="false">jolt fmt</button>
              <button type="button" class="line-tab" role="tab" data-cli="init" aria-selected="false">jolt init</button>
              <button type="button" class="line-tab" role="tab" data-cli="check" aria-selected="false">jolt check</button>
            </div>
            <div class="mini-term" id="cli-out">$ jolt build --release
✓ compiled 14 modules in 0.42s
✓ dist/app (102 KB · stripped)</div>
          </div>

          <div class="targets-strip" aria-label="Cross-compilation targets">
            <span class="targets-label">--target</span>
            <span>linux-x64</span>
            <span>linux-arm64</span>
            <span>macos-arm64</span>
            <span>windows-x64</span>
            <span>android</span>
            <span>ios</span>
          </div>
        </div>
      </div>
    </section>
  </main>
"""
    return render_shell(
        title="Jolt | TypeScript syntax. Native speed.",
        description="A fast native language you already know how to read. Within reach of C, with compiler-inferred ownership — no garbage collector, no lifetime annotations, one binary.",
        base="./",
        version=version,
        active_nav="home",
        body_html=body,
    )


def _is_jolt_lang(lang: str) -> bool:
    return lang == "Jolt" or lang.startswith("Jolt ")


def _fmt_num(val: float) -> str:
    return f"{val:,.2f}"


def _fmt_cpu_html(raw: str) -> str:
    m = re.match(r"^([^\s(]+)\s*\(([^)]+)\)$", raw.strip())
    if not m:
        return html.escape(raw)
    return f'{html.escape(m.group(1))}<span class="cell-sub">{html.escape(m.group(2))}</span>'


def _fmt_latency_html(raw: str) -> str:
    parts = raw.split(" / ")
    if len(parts) == 4:
        return (
            f'{html.escape(parts[0] + " / " + parts[1])}'
            f'<span class="cell-sub">{html.escape(parts[2] + " / " + parts[3])}</span>'
        )
    return html.escape(raw)


def filter_changelog_from(md_text: str, min_version: tuple[int, int, int]) -> str:
    kept: list[str] = []
    started = False
    for line in md_text.splitlines():
        stripped = line.strip()
        if not started:
            if stripped.startswith("# ") and not kept:
                kept.append(line)
                kept.append("")
                continue
            m = re.match(r"^##\s+v(\d+)\.(\d+)\.(\d+)\b", stripped)
            if not m:
                continue
            started = True
        else:
            m = re.match(r"^##\s+v(\d+)\.(\d+)\.(\d+)\b", stripped)
        if m:
            ver = (int(m.group(1)), int(m.group(2)), int(m.group(3)))
            if ver < min_version:
                break
        kept.append(line)
    return "\n".join(kept).rstrip() + "\n"


def build_benchmarks_page(version: str, bench_data: dict[str, Any]) -> str:
    workloads: list[dict[str, Any]] = bench_data["workloads"]
    tier_counts = {
        "all": len(workloads),
        "simple": sum(1 for w in workloads if w["tier"] == "simple"),
        "advanced": sum(1 for w in workloads if w["tier"] == "advanced"),
        "stress": sum(1 for w in workloads if w["tier"] == "stress"),
    }

    default_w = workloads[0]
    default_jolt = next((r for r in default_w["rows"] if _is_jolt_lang(r["lang"])), None)

    rail_html = "".join(
        (
            f'<button type="button" class="explorer-item" role="tab" '
            f'data-exp-id="{html.escape(w["id"], quote=True)}" '
            f'aria-selected="{"true" if idx == 0 else "false"}">'
            f'<span class="explorer-item-name">{html.escape(w["id"])}</span>'
            f'<span class="explorer-item-rank{" is-win" if j_rank == 1 else ""}">#{j_rank}</span>'
            f"</button>"
        )
        for idx, w in enumerate(workloads)
        for j_rank in [next((r["rank"] for r in w["rows"] if _is_jolt_lang(r["lang"])), 0)]
    )

    sorted_bars = sorted(default_w["rows"], key=lambda r: r["time_ms"])
    max_bar = max((r["time_ms"] for r in sorted_bars), default=1.0)
    jolt_bar_rank = next((i + 1 for i, r in enumerate(sorted_bars) if _is_jolt_lang(r["lang"])), 1)
    if jolt_bar_rank == 1:
        bar_summary = "<strong>Jolt #1</strong> fastest"
    else:
        ratio = (default_jolt["time_ms"] / sorted_bars[0]["time_ms"]) if default_jolt else 1.0
        bar_summary = f"<strong>Jolt #{jolt_bar_rank}</strong> · {ratio:.2f}× of #1"

    bars_html = "".join(
        f'<div class="exp-row{" is-jolt" if _is_jolt_lang(r["lang"]) else ""}">'
        f'<div class="exp-lang">{html.escape(r["lang"])}</div>'
        f'<div class="exp-track"><div class="exp-fill" style="width:{max(4.0, (r["time_ms"] / max_bar) * 100.0):.1f}%"></div></div>'
        f'<div class="exp-val">{_fmt_num(r["time_ms"])} ms</div>'
        f"</div>"
        for r in sorted_bars
    )

    detail_rows_html = "".join(
        f'<tr class="{"is-jolt" if _is_jolt_lang(r["lang"]) else ""}">'
        f'<td class="num">#{r["rank"]}</td>'
        f'<td>{html.escape(r["lang"])}</td>'
        f'<td class="num">{_fmt_num(r["time_ms"])} ms</td>'
        f'<td class="num">{_fmt_num(r["ram_mb"])} MB</td>'
        f'<td class="num">{html.escape(str(r["throughput"]))}</td>'
        f'<td class="num">{_fmt_cpu_html(str(r["cpu"]))}</td>'
        f'<td class="num">{_fmt_latency_html(str(r["latency"]))}</td>'
        f'<td class="num">{html.escape(str(r["dropped"]))}/{html.escape(str(r["errors"]))}</td>'
        f"</tr>"
        for r in default_w["rows"]
    )

    podium_rows_html = "".join(
        f'<tr class="{"is-jolt" if _is_jolt_lang(p["lang"]) else ""}">'
        f'<td class="num">#{p["rank"]}</td>'
        f'<td>{html.escape(p["lang"])}</td>'
        f'<td class="num">{p["w1"]}</td>'
        f'<td class="num">{p["w2"]}</td>'
        f'<td class="num">{p["w3"]}</td>'
        f'<td class="num">{p["w4"]}</td>'
        f'<td class="num">{html.escape(str(p["top3"]))}</td>'
        f'<td class="num">{html.escape(str(p.get("geomean", "-")))}</td>'
        f'<td class="num">{html.escape(str(p["lowest_rss"]))}</td>'
        f"</tr>"
        for p in bench_data["podium"]
    )

    tier_podiums = bench_data.get("tier_podiums", {})
    tier_tables_html = ""
    for t_key, t_title in [
        ("simple", f"Simple Tier ({tier_counts['simple']} Workloads)"),
        ("advanced", f"Advanced Tier ({tier_counts['advanced']} Workloads)"),
        ("stress", f"Stress Tier ({tier_counts['stress']} Workloads)"),
    ]:
        rows = tier_podiums.get(t_key, [])
        if not rows:
            continue
        t_rows_html = "".join(
            f'<tr class="{"is-jolt" if _is_jolt_lang(p["lang"]) else ""}">'
            f'<td class="num">#{p["rank"]}</td>'
            f'<td>{html.escape(p["lang"])}</td>'
            f'<td class="num">{p["w1"]}</td>'
            f'<td class="num">{p["w2"]}</td>'
            f'<td class="num">{p["w3"]}</td>'
            f'<td class="num">{p["w4"]}</td>'
            f'<td class="num">{html.escape(str(p["geomean"]))}</td>'
            f"</tr>"
            for p in rows
        )
        tier_tables_html += f"""
      <h3 class="bench-section-title" style="font-size:1.1rem;margin-top:24px;">{t_title}</h3>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th class="num">Rank</th>
              <th>Language</th>
              <th class="num">#1</th>
              <th class="num">#2</th>
              <th class="num">#3</th>
              <th class="num">#4</th>
              <th class="num">Geo-Mean (% of #1)</th>
            </tr>
          </thead>
          <tbody>
            {t_rows_html}
          </tbody>
        </table>
      </div>"""

    binary_rows_html = "".join(
        f'<tr class="{"is-jolt" if _is_jolt_lang(b["lang"]) else ""}">'
        f'<td>{html.escape(b["lang"])}</td>'
        f'<td class="num">{html.escape(str(b["simple"]))}</td>'
        f'<td class="num">{html.escape(str(b["advanced"]))}</td>'
        f'<td>{html.escape(str(b["memory_model"]))}</td>'
        f"</tr>"
        for b in bench_data["binaries"]
    )

    def _workload_source_links(w: dict[str, Any]) -> str:
        tier = w["tier"]
        wid = w["id"]
        slug = wid[len(tier) + 1:] if wid.startswith(f"{tier}_") else wid
        items = [
            ("Jolt", "jt"),
            ("C", "c"),
            ("Rust", "rs"),
            ("Go", "go"),
        ]
        links = " · ".join(
            f'<a href="{REPO_URL}/blob/main/bench/{html.escape(tier)}/{html.escape(slug)}/{html.escape(slug)}.{ext}" '
            f'target="_blank" rel="noopener noreferrer">{label}</a>'
            for label, ext in items
        )
        return f'<span class="explorer-sources-label">Source:</span> {links}'

    default_sources_html = _workload_source_links(default_w)

    meta = bench_data.get("meta", {})
    env_items: list[tuple[str, str]] = []
    if meta.get("cpu"):
        cores_str = f" ({meta['cores']} cores)" if meta.get("cores") else ""
        ram_str = f" · {meta['ram_gb']} GB RAM" if meta.get("ram_gb") else ""
        env_items.append(("Machine", f"{meta['cpu']}{cores_str}{ram_str}"))
    if meta.get("os") or meta.get("kernel"):
        os_str = str(meta.get("os", "")).strip()
        kern_str = f"kernel {meta['kernel']}" if meta.get("kernel") else ""
        env_items.append(("OS / Kernel", " · ".join(p for p in [os_str, kern_str] if p)))
    if meta.get("date_utc"):
        env_items.append(("Run date (UTC)", str(meta["date_utc"])))
    if meta.get("jolt_version") or meta.get("jolt_commit"):
        jv = " ".join(p for p in [str(meta.get("jolt_version", "")).strip(), f"({meta['jolt_commit']})" if meta.get("jolt_commit") else ""] if p)
        env_items.append(("Jolt", jv))
    if meta.get("gcc_version"):
        env_items.append(("C compiler", str(meta["gcc_version"])))
    if meta.get("rustc_version"):
        env_items.append(("Rust compiler", str(meta["rustc_version"])))
    if meta.get("go_version"):
        env_items.append(("Go compiler", str(meta["go_version"])))

    env_rows_html = "".join(
        f'<tr><td>{html.escape(k)}</td><td><code>{html.escape(v)}</code></td></tr>'
        for k, v in env_items
    )
    if not env_rows_html:
        env_rows_html = (
            '<tr><td>Methodology</td><td>'
            f'{html.escape(str(meta.get("runs", 3)))}-run medians · '
            f'{html.escape(str(meta.get("leak_audit_passed", tier_counts["all"])))} / {tier_counts["all"]} leak-audited · '
            'machine, kernel, and compiler versions are recorded automatically by <code>bench/run.py --json</code>.'
            '</td></tr>'
        )

    build_flags = meta.get("build_flags") if isinstance(meta.get("build_flags"), dict) else {}
    jolt_flags = str(build_flags.get("jolt", meta.get("jolt_build", "jolt build --release (default portable target)")))
    c_flags = str(build_flags.get("c", "gcc -O3 (no LTO, portable target)"))
    rust_flags = str(build_flags.get("rust", "cargo build --release (opt-level = 3, lto = \"thin\", portable target)"))
    go_flags = str(build_flags.get("go", "go build"))

    body = f"""
  <main class="page-wrap">
    <div class="container">
      <h1 class="hero-h1" style="font-size:clamp(2rem,3.6vw,2.8rem);max-width:none;margin-bottom:24px;">Benchmarks</h1>

      <section id="bench-explorer" class="explorer-frame" style="margin-top:0;" aria-label="Workload Explorer">
        <div class="explorer-bar">
          <div class="explorer-tabs" role="tablist" aria-label="Workload tier filter">
            <button type="button" class="explorer-tab" role="tab" data-exp-tier="all" aria-selected="true">All<span class="explorer-tab-count">{tier_counts["all"]}</span></button>
            <button type="button" class="explorer-tab" role="tab" data-exp-tier="simple" aria-selected="false">Simple<span class="explorer-tab-count">{tier_counts["simple"]}</span></button>
            <button type="button" class="explorer-tab" role="tab" data-exp-tier="advanced" aria-selected="false">Advanced<span class="explorer-tab-count">{tier_counts["advanced"]}</span></button>
            <button type="button" class="explorer-tab" role="tab" data-exp-tier="stress" aria-selected="false">Stress<span class="explorer-tab-count">{tier_counts["stress"]}</span></button>
          </div>
          <div class="explorer-controls">
            <div class="explorer-metric-group" role="tablist" aria-label="Bar chart metric">
              <button type="button" class="explorer-metric-btn" role="tab" data-exp-metric="time" aria-selected="true">Time (ms)</button>
              <button type="button" class="explorer-metric-btn" role="tab" data-exp-metric="ram" aria-selected="false">RAM (MB)</button>
            </div>
            <kbd class="explorer-kbd" title="Use Up and Down arrow keys to switch workloads">↑↓</kbd>
          </div>
        </div>

        <div class="explorer-grid">
          <div id="exp-rail" class="explorer-rail" role="tablist" aria-label="Workloads">
            {rail_html}
          </div>

          <div class="explorer-canvas">
            <div class="explorer-head">
              <div class="explorer-title-row">
                <h2 id="exp-name" class="explorer-name">{html.escape(default_w["id"])}</h2>
                <span id="exp-meta" class="explorer-meta">{html.escape(default_w["tier"])}</span>
              </div>
              <p id="exp-desc" class="explorer-desc">{html.escape(default_w["description"])}</p>
              <div id="exp-sources" class="explorer-sources">{default_sources_html}</div>
            </div>

            <div class="explorer-bars-wrap">
              <div class="explorer-subhead">
                <span id="exp-bar-label">Median time (ms) · lower is better</span>
                <span id="exp-bar-summary">{bar_summary}</span>
              </div>
              <div id="exp-bars" class="exp-bars">
                {bars_html}
              </div>
            </div>

            <div class="explorer-tbl-wrap">
              <table class="explorer-tbl">
                <thead>
                  <tr>
                    <th class="num">#</th>
                    <th>Language</th>
                    <th class="num">Time</th>
                    <th class="num">RAM</th>
                    <th class="num">Throughput</th>
                    <th class="num">CPU<span class="cell-sub">user / sys</span></th>
                    <th id="exp-lat-hdr" class="num">Latency<span class="cell-sub">p50 / p95 / p99</span></th>
                    <th class="num">Drop/Err</th>
                  </tr>
                </thead>
                <tbody id="exp-tbody">
                  {detail_rows_html}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      </section>

      <h2 class="bench-section-title">Overall Podium ({tier_counts["all"]} Workloads)</h2>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th class="num">Rank</th>
              <th>Language</th>
              <th class="num">#1</th>
              <th class="num">#2</th>
              <th class="num">#3</th>
              <th class="num">#4</th>
              <th class="num">Top-3</th>
              <th class="num">Geo-Mean</th>
              <th class="num">Lowest RSS</th>
            </tr>
          </thead>
          <tbody>
            {podium_rows_html}
          </tbody>
        </table>
      </div>
      {tier_tables_html}

      <h2 class="bench-section-title">Binary Size &amp; Memory Model</h2>
      <div class="table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>Language</th>
              <th class="num">Simple Suite Binary</th>
              <th class="num">Advanced Suite Binary</th>
              <th>Memory Model</th>
            </tr>
          </thead>
          <tbody>
            {binary_rows_html}
          </tbody>
        </table>
      </div>

      <h2 class="bench-section-title">Methodology, Libraries &amp; Reproduce</h2>
      <div class="bench-method">
        <p><strong>What is actually being compared:</strong> Every workload is implemented four times under <a href="{REPO_URL}/tree/main/bench" target="_blank" rel="noopener noreferrer"><code>bench/</code></a>. The Rust suite uses Tokio, Hyper, <code>serde_json</code>, <code>flate2</code>, and <code>regex</code>; the C suite uses <code>libwebsockets</code>, <code>nghttp2</code>, <code>cJSON</code>, OpenSSL, PCRE2, and <code>zlib</code>; Go uses its standard library and <code>x/net</code>; Jolt uses its built-in <code>std/*</code> modules. Networking, HTTP, JSON, regex, and crypto results therefore compare standard libraries and ecosystems as much as raw language codegen. All 23 workloads—including where C, Rust, or Go lead—are shown above.</p>

        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>Item</th>
                <th>Details</th>
              </tr>
            </thead>
            <tbody>
              {env_rows_html}
              <tr><td>Jolt build flags</td><td><code>{html.escape(jolt_flags)}</code></td></tr>
              <tr><td>C build flags</td><td><code>{html.escape(c_flags)}</code></td></tr>
              <tr><td>Rust build flags</td><td><code>{html.escape(rust_flags)}</code></td></tr>
              <tr><td>Go build flags</td><td><code>{html.escape(go_flags)}</code></td></tr>
            </tbody>
          </table>
        </div>

        <p><strong>Reproduce locally:</strong> Clone <a href="{REPO_URL}" target="_blank" rel="noopener noreferrer"><code>WRTH-HQ/jolt</code></a> and run:</p>
        <pre><code>python3 bench/run.py --tier advanced
# Or run all 23 workloads with native CPU flags (-march=native / --cpu native):
python3 bench/run.py --native --json bench-results.json</code></pre>
        <p><strong>Help improve the C, Rust, and Go implementations:</strong> If you spot an unidiomatic or slower implementation in any language, open a PR or join <a href="{REPO_URL}/discussions" target="_blank" rel="noopener noreferrer">GitHub Discussions</a>—faster baselines make the suite more useful for everyone.</p>
      </div>
    </div>
  </main>
"""
    return render_shell(
        title="Benchmarks | Jolt",
        description=f"Interactive {tier_counts['all']}-workload benchmark suite comparing Jolt against C, Rust, and Go across time, throughput, latency, peak RAM, and CPU.",
        base="../",
        version=version,
        active_nav="benchmarks",
        body_html=body,
        extra_scripts='<script defer src="../assets/benchmarks-data.js"></script>\n  ',
    )


def build_changelog_page(version: str) -> str:
    raw_changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    changelog_md = filter_changelog_from(raw_changelog, (0, 8, 3))
    body_md, _, toc, _ = markdown_to_html(changelog_md, None, "../")
    toc_items = "".join(
        f'<li><a href="#{slug}" class="depth-{depth}">{html.escape(text)}</a></li>'
        for depth, slug, text in toc[:40]
    )
    footer_html = render_footer("../", version, docs=True)
    body = f"""
  <div class="docs-shell">
    <div class="docs-scroll" id="docs-scroll" tabindex="-1">
      <div class="docs-layout docs-layout-changelog">
        <main class="docs-main prose" style="max-width: 82ch;">
          {body_md}
          {footer_html}
        </main>
        <div class="docs-spacer-right" aria-hidden="true"></div>
      </div>
    </div>
    <div class="docs-overlay">
      <div class="docs-layout docs-layout-changelog">
        <div class="docs-overlay-hole" aria-hidden="true"></div>
        <aside class="docs-toc" aria-label="Releases">
          <p class="toc-title">Releases</p>
          <ul class="toc-list">{toc_items}</ul>
        </aside>
      </div>
    </div>
  </div>
"""
    return render_shell(
        title="Changelog | Jolt",
        description="Release history and changelog for the Jolt programming language from v0.8.3 onwards.",
        base="../",
        version=version,
        active_nav="changelog",
        body_html=body,
        page_class="page-docs",
        include_footer=False,
    )


def build_sidebar(current_url: str, base: str) -> str:
    groups_html: list[str] = []
    chevron = (
        '<svg class="sidebar-chevron" width="12" height="12" viewBox="0 0 24 24" '
        'fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true">'
        '<path d="M9 6l6 6-6 6"/></svg>'
    )
    for group_name, _, items, collapsible in DOC_SECTIONS:
        links = "".join(
            f'<li><a href="{base}{url}" class="{"active" if url == current_url else ""}">{html.escape(label)}</a></li>'
            for _, label, url in items
        )
        if collapsible:
            is_open = any(url == current_url for _, _, url in items)
            has_readme = any(src.endswith("/README.md") or src == "README.md" for src, _, _ in items)
            count = len(items) - 1 if has_readme and len(items) > 1 else len(items)
            open_attr = " open" if is_open else ""
            groups_html.append(
                f'<details class="sidebar-group sidebar-collapsible"{open_attr}>'
                f'<summary class="sidebar-heading sidebar-toggle">'
                f'<span class="sidebar-toggle-label">{html.escape(group_name)}'
                f'<span class="sidebar-count">{count}</span></span>'
                f"{chevron}"
                f"</summary>"
                f'<ul class="sidebar-list">{links}</ul>'
                f"</details>"
            )
        else:
            groups_html.append(
                f'<div class="sidebar-group">'
                f'<div class="sidebar-heading">{html.escape(group_name)}</div>'
                f'<ul class="sidebar-list">{links}</ul>'
                f"</div>"
            )
    return "".join(groups_html)


def build_docs(version: str) -> list[dict[str, str]]:
    flat_docs: list[tuple[str, str, str, str, str]] = []
    for section, nav_key, items, _ in DOC_SECTIONS:
        for src_rel, label, url in items:
            if (DOCS_DIR / src_rel).exists():
                flat_docs.append((section, nav_key, src_rel, label, url))

    search_entries: list[dict[str, str]] = [
        {
            "title": "Benchmarks (23 Workloads)",
            "section": "Performance",
            "url": "benchmarks/",
            "headings": "http1 http2 ws sse udp gzip crypto json map regex concurrency io etl_agg api_service soa_sim arena_burst rss leaks",
            "excerpt": "Head-to-head benchmarks comparing Jolt against C, Rust, and Go across 23 workloads.",
        },
        {
            "title": "Changelog",
            "section": "Releases",
            "url": "changelog/",
            "headings": f"v{version} release notes history",
            "excerpt": "Complete release history and commit log for Jolt.",
        },
    ]

    for idx, (section, nav_key, src_rel, label, url) in enumerate(flat_docs):
        src_path = DOCS_DIR / src_rel
        out_path = DIST_DIR / url / "index.html"
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_rel = out_path.relative_to(DIST_DIR).as_posix()
        base = base_prefix(out_rel)

        md_text = src_path.read_text(encoding="utf-8")
        content_html, h1, toc, excerpt = markdown_to_html(md_text, src_rel, base, strip_nav_bar=True)
        page_title = h1 or label

        prev_html = "<div></div>"
        if idx > 0:
            _, _, _, prev_label, prev_url = flat_docs[idx - 1]
            prev_html = (
                f'<a class="pager-link prev" href="{base}{prev_url}">'
                f'<span class="pager-dir">← Previous</span>'
                f'<span class="pager-title">{html.escape(prev_label)}</span></a>'
            )

        next_html = "<div></div>"
        if idx + 1 < len(flat_docs):
            _, _, _, next_label, next_url = flat_docs[idx + 1]
            next_html = (
                f'<a class="pager-link next" href="{base}{next_url}">'
                f'<span class="pager-dir">Next →</span>'
                f'<span class="pager-title">{html.escape(next_label)}</span></a>'
            )

        toc_html = "".join(
            f'<li><a href="#{slug}" class="depth-{depth}">{html.escape(text)}</a></li>'
            for depth, slug, text in toc
        )
        toc_aside = (
            f'<aside class="docs-toc" aria-label="On this page">'
            f'<p class="toc-title">On this page</p>'
            f'<ul class="toc-list">{toc_html}</ul></aside>'
            if toc_html
            else '<aside class="docs-toc"></aside>'
        )
        footer_html = render_footer(base, version, docs=True)

        body = f"""
  <div class="docs-shell">
    <div class="docs-scroll" id="docs-scroll" tabindex="-1">
      <div class="docs-layout">
        <div class="docs-spacer-left" aria-hidden="true"></div>
        <main class="docs-main">
          <article class="prose">
            {content_html}
          </article>
          <nav class="docs-pager" aria-label="Pagination">
            {prev_html}
            {next_html}
          </nav>
          {footer_html}
        </main>
        <div class="docs-spacer-right" aria-hidden="true"></div>
      </div>
    </div>
    <div class="docs-overlay">
      <div class="docs-layout">
        <aside id="docs-sidebar" class="docs-sidebar" aria-label="Documentation">
          {build_sidebar(url, base)}
        </aside>
        <div class="docs-overlay-hole" aria-hidden="true"></div>
        {toc_aside}
      </div>
    </div>
  </div>
"""
        full_html = render_shell(
            title=f"{page_title} | Jolt Docs",
            description=excerpt or f"Jolt documentation for {page_title}.",
            base=base,
            version=version,
            active_nav=nav_key,
            body_html=body,
            has_sidebar=True,
            page_class="page-docs",
            include_footer=False,
        )
        out_path.write_text(full_html, encoding="utf-8")

        search_entries.append(
            {
                "title": page_title,
                "section": section,
                "url": url,
                "headings": " ".join(text for _, _, text in toc),
                "excerpt": excerpt,
            }
        )

    return search_entries


def main() -> None:
    version = read_version()
    if DIST_DIR.exists():
        shutil.rmtree(DIST_DIR)
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    shutil.copytree(ASSETS_DIR, DIST_DIR / "assets")

    (DIST_DIR / "index.html").write_text(build_homepage(version), encoding="utf-8")

    bench_raw = (DATA_DIR / "benchmarks.json").read_text(encoding="utf-8")
    bench_data = json.loads(bench_raw)
    bench_compact = json.dumps(bench_data, ensure_ascii=False)

    bench_dir = DIST_DIR / "benchmarks"
    bench_dir.mkdir(parents=True, exist_ok=True)
    (bench_dir / "index.html").write_text(build_benchmarks_page(version, bench_data), encoding="utf-8")
    (bench_dir / "data.json").write_text(bench_raw, encoding="utf-8")
    (DIST_DIR / "assets" / "benchmarks-data.js").write_text(
        f"window.__JOLT_BENCHMARKS__ = {bench_compact};\n",
        encoding="utf-8",
    )

    changelog_dir = DIST_DIR / "changelog"
    changelog_dir.mkdir(parents=True, exist_ok=True)
    (changelog_dir / "index.html").write_text(build_changelog_page(version), encoding="utf-8")

    search_entries = build_docs(version)
    search_json = json.dumps(search_entries, ensure_ascii=False)
    (DIST_DIR / "search-index.json").write_text(search_json, encoding="utf-8")
    (DIST_DIR / "assets" / "search-index.js").write_text(
        f"window.__JOLT_SEARCH__ = {search_json};\n",
        encoding="utf-8",
    )
    print(f"Built Jolt v{version} website -> {DIST_DIR} ({len(search_entries)} indexed pages)")


if __name__ == "__main__":
    main()
