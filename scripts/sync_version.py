#!/usr/bin/env python3
"""Sync root VERSION into the three JSON manifests (or verify with --check)."""

from __future__ import annotations

import argparse
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
VERSION_FILE = ROOT / "VERSION"
MANIFESTS = (
    ROOT / "compiler/jolt.json",
    ROOT / "lib/core/jolt.json",
    ROOT / "editors/vscode/package.json",
)
VERSION_RE = re.compile(r'^(\s*"version"\s*:\s*")([^"]+)(")', re.MULTILINE)


def read_version() -> str:
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"error: invalid version {version!r} in {VERSION_FILE}")
    return version


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Sync VERSION into JSON manifests.")
    parser.add_argument("--check", action="store_true", help="Exit non-zero if any manifest differs.")
    args = parser.parse_args(argv)

    version = read_version()
    mismatches: list[str] = []
    for path in MANIFESTS:
        text = path.read_text(encoding="utf-8")
        m = VERSION_RE.search(text)
        if not m:
            raise SystemExit(f"error: no version field found in {path}")
        current = m.group(2)
        if current == version:
            continue
        rel = path.relative_to(ROOT).as_posix()
        if args.check:
            mismatches.append(f"{rel}: expected {version}, found {current}")
        else:
            updated, count = VERSION_RE.subn(rf"\g<1>{version}\g<3>", text, count=1)
            if count != 1:
                raise SystemExit(f"error: failed to update version in {path}")
            path.write_text(updated, encoding="utf-8")
            print(f"updated {rel} -> {version}")

    if mismatches:
        for line in mismatches:
            print(f"version mismatch: {line}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
