#!/usr/bin/env python3
import json
import os
import re

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STD_DIR = os.path.join(ROOT, "lib", "std")
OUT = os.path.join(ROOT, "compiler", "syntax", "stdSources.jt")

CORE_FILES = [
    os.path.join(STD_DIR, "core", "array.jt"),
    os.path.join(STD_DIR, "core", "collection.jt"),
]

IMPORT_RE = re.compile(r'\bfrom\s+["\'](std/[^"\']+)["\']')


def jolt_string_literal(text: str) -> str:
    return json.dumps(text, ensure_ascii=True)


def discover_modules() -> dict[str, str]:
    modules: dict[str, str] = {}
    for root, dirs, files in os.walk(STD_DIR):
        rel_dir = os.path.relpath(root, STD_DIR).replace("\\", "/")
        if rel_dir == "core" or rel_dir.startswith("core/"):
            dirs[:] = []
            continue
        dirs.sort()
        for fname in sorted(files):
            if not fname.endswith(".jt"):
                continue
            full = os.path.join(root, fname)
            stem = fname[:-3]
            if rel_dir == ".":
                mod_name = f"std/{stem}"
            elif stem == "mod":
                mod_name = f"std/{rel_dir}"
            else:
                mod_name = f"std/{rel_dir}/{stem}"
            modules[mod_name] = open(full, "r", encoding="utf-8").read()
    return modules


def extract_deps(source: str, all_modules: set[str]) -> list[str]:
    deps: list[str] = []
    for match in IMPORT_RE.finditer(source):
        dep = match.group(1)
        if dep in all_modules and dep not in deps:
            deps.append(dep)
    return deps


def topo_sort(modules: dict[str, str], deps_map: dict[str, list[str]]) -> list[str]:
    visited: set[str] = set()
    visiting: set[str] = set()
    order: list[str] = []

    def visit(name: str) -> None:
        if name in visited:
            return
        if name in visiting:
            raise RuntimeError(f"cyclic std dependency involving {name}")
        visiting.add(name)
        for dep in deps_map[name]:
            visit(dep)
        visiting.remove(name)
        visited.add(name)
        order.append(name)

    for name in sorted(modules.keys()):
        visit(name)
    return order


def main() -> None:
    prelude = "\n".join(open(path, "r", encoding="utf-8").read().rstrip("\n") for path in CORE_FILES) + "\n"
    modules = discover_modules()
    all_names = set(modules.keys())
    deps_map = {name: extract_deps(src, all_names) for name, src in modules.items()}
    ordered = topo_sort(modules, deps_map)
    public_names = sorted(
        name for name in ordered if name.count("/") == 1 and not name.startswith("std/sys")
    )

    lines = [
        "export type StdModule = {",
        "  name: string;",
        "  source: string;",
        "  deps: string[];",
        "};",
        "",
        "export function stdModuleNames(): string[] {",
        "  return [",
    ]
    for name in public_names:
        lines.append(f"    {jolt_string_literal(name)},")
    lines += [
        "  ];",
        "}",
        "",
        "export function stdLibrary(): StdModule[] {",
        "  return [",
        f'    {{ name: "", source: {jolt_string_literal(prelude)}, deps: [] }},',
    ]
    for name in ordered:
        deps_lit = ", ".join(jolt_string_literal(d) for d in deps_map[name])
        lines.append(
            f"    {{ name: {jolt_string_literal(name)}, source: {jolt_string_literal(modules[name])}, deps: [{deps_lit}] }},"
        )
    lines += [
        "  ];",
        "}",
        "",
    ]
    with open(OUT, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"wrote {OUT} ({len(ordered)} modules, {len(public_names)} public + prelude)")


if __name__ == "__main__":
    main()
