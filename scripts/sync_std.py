#!/usr/bin/env python3
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STD_DIR = os.path.join(ROOT, "lib", "std")
OUT = os.path.join(ROOT, "compiler", "syntax", "stdSources.jt")

CORE_FILES = [
    os.path.join(STD_DIR, "core", "array.jt"),
    os.path.join(STD_DIR, "core", "collection.jt"),
]


def jolt_string_literal(text: str) -> str:
    return json.dumps(text, ensure_ascii=True)


def discover_public_names() -> list[str]:
    names: list[str] = []
    for entry in sorted(os.listdir(STD_DIR)):
        if entry in ("core", "sys") or entry.startswith("."):
            continue
        full = os.path.join(STD_DIR, entry)
        if os.path.isdir(full) and os.path.exists(os.path.join(full, "mod.jt")):
            names.append(f"std/{entry}")
        elif entry.endswith(".jt"):
            names.append(f"std/{entry[:-3]}")
    return sorted(names)


def main() -> None:
    prelude = "\n".join(
        open(path, "r", encoding="utf-8").read().rstrip("\n") for path in CORE_FILES
    ) + "\n"
    public_names = discover_public_names()

    lines = [
        "export function stdModuleNames(): string[] {",
        "  return [",
    ]
    for name in public_names:
        lines.append(f"    {jolt_string_literal(name)},")
    lines += [
        "  ];",
        "}",
        "",
        "export function stdPrelude(): string {",
        f"  return {jolt_string_literal(prelude)};",
        "}",
        "",
    ]
    with open(OUT, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"wrote {OUT} ({len(public_names)} public names + prelude fallback)")


if __name__ == "__main__":
    main()
