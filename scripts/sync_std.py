#!/usr/bin/env python3
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STD_DIR = os.path.join(ROOT, "std")
OUT = os.path.join(ROOT, "src", "syntax", "stdSources.jt")

CORE_FILES = [
    os.path.join(STD_DIR, "core", "array.jt"),
    os.path.join(STD_DIR, "core", "collections.jt"),
]

MODULE_NAMES = [
    "std/collections",
    "std/crypto",
    "std/fs",
    "std/io",
    "std/json",
    "std/math",
    "std/mem",
    "std/net",
    "std/os",
    "std/path",
    "std/process",
    "std/random",
    "std/regex",
    "std/test",
    "std/time",
    "std/http",
]


def jolt_string_literal(text: str) -> str:
    return json.dumps(text, ensure_ascii=True)


def main() -> None:
    prelude = "\n".join(open(path, "r", encoding="utf-8").read().rstrip("\n") for path in CORE_FILES) + "\n"
    lines = [
        "export type StdModule = {",
        "  name: string;",
        "  source: string;",
        "};",
        "",
        "export function stdModuleNames(): string[] {",
        "  return [",
    ]
    for name in MODULE_NAMES:
        lines.append(f"    {jolt_string_literal(name)},")
    lines += [
        "  ];",
        "}",
        "",
        "export function stdLibrary(): StdModule[] {",
        "  return [",
        f'    {{ name: "", source: {jolt_string_literal(prelude)} }},',
    ]
    for name in MODULE_NAMES:
        filename = name.split("/", 1)[1] + ".jt"
        src = open(os.path.join(STD_DIR, filename), "r", encoding="utf-8").read()
        lines.append(f"    {{ name: {jolt_string_literal(name)}, source: {jolt_string_literal(src)} }},")
    lines += [
        "  ];",
        "}",
        "",
    ]
    with open(OUT, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"wrote {OUT} ({len(MODULE_NAMES)} modules + prelude)")


if __name__ == "__main__":
    main()
