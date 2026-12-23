#!/usr/bin/env python3
"""Generate or update the automated Release PR from Conventional Commits."""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RELEASE_BRANCH = "release/next"
BASE_BRANCH = "main"

TYPE_ORDER = [
    "feat",
    "fix",
    "perf",
    "refactor",
    "build",
    "test",
    "docs",
    "ci",
    "chore",
    "other",
]

CONVENTIONAL_RE = re.compile(
    r"^(?P<type>[a-zA-Z][a-zA-Z0-9_-]*)(?:\((?P<scope>[^)]+)\))?(?P<bang>!)?:\s*(?P<desc>.+?)\s*$"
)
PR_SUFFIX_RE = re.compile(r"\s+\(#\d+\)$")
RELEASE_SUBJECT_RE = re.compile(r"^chore\(release\):\s+v\d+\.\d+\.\d+")


def run(cmd: list[str], *, check: bool = True, capture: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        cwd=ROOT,
        text=True,
        capture_output=capture,
        check=check,
    )


def detect_repo_slug() -> str:
    env_repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if env_repo:
        return env_repo
    url = run(["git", "remote", "get-url", "origin"]).stdout.strip()
    match = re.search(r"github\.com[:/](?P<slug>[^/]+/[^/.]+?)(?:\.git)?$", url)
    if not match:
        raise RuntimeError(f"cannot determine GitHub owner/repo from remote URL: {url}")
    return match.group("slug")


def latest_release_tag() -> str:
    gh_res = run(
        [
            "gh",
            "release",
            "list",
            "--limit",
            "20",
            "--json",
            "tagName,isDraft",
            "--jq",
            "[.[] | select(.isDraft | not)][0].tagName // empty",
        ],
        check=False,
    )
    if gh_res.returncode == 0:
        published = gh_res.stdout.strip()
        if published and run(["git", "rev-parse", "--quiet", "--verify", f"refs/tags/{published}"], check=False).returncode == 0:
            return published
    res = run(["git", "describe", "--tags", "--abbrev=0", "--match", "v*"], check=False)
    tag = res.stdout.strip()
    if res.returncode != 0 or not tag:
        raise RuntimeError("no existing v* release tag found in repository")
    return tag


def parse_version(tag: str) -> tuple[int, int, int]:
    match = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)", tag.strip())
    if not match:
        raise RuntimeError(f"invalid semantic version: {tag}")
    return int(match.group(1)), int(match.group(2)), int(match.group(3))


def collect_commits(prev_tag: str) -> list[dict[str, object]]:
    sep = "\x1e"
    field_sep = "\x1f"
    out = run(
        [
            "git",
            "log",
            "--no-merges",
            f"{prev_tag}..HEAD",
            f"--format=%H{field_sep}%h{field_sep}%s{field_sep}%b{sep}",
        ]
    ).stdout
    commits: list[dict[str, object]] = []
    for raw in out.split(sep):
        raw = raw.strip()
        if not raw:
            continue
        parts = raw.split(field_sep, 3)
        if len(parts) < 3:
            continue
        full_sha = parts[0].strip()
        short_sha = parts[1].strip()
        subject = parts[2].strip()
        body = parts[3].strip() if len(parts) > 3 else ""
        if RELEASE_SUBJECT_RE.match(subject):
            continue
        clean_subject = PR_SUFFIX_RE.sub("", subject)
        match = CONVENTIONAL_RE.match(clean_subject)
        if match:
            ctype = match.group("type").lower()
            scope = (match.group("scope") or "").strip()
            bang = bool(match.group("bang"))
            desc = match.group("desc").strip()
        else:
            ctype = "other"
            scope = ""
            bang = False
            desc = clean_subject
        breaking = bang or ("BREAKING CHANGE:" in body) or ("BREAKING-CHANGE:" in body)
        commits.append(
            {
                "full": full_sha,
                "short": short_sha,
                "type": ctype if ctype in TYPE_ORDER else "other",
                "scope": scope,
                "desc": desc,
                "breaking": breaking,
            }
        )
    return commits


def compute_next_version(prev_tag: str, commits: list[dict[str, object]], override: str) -> str:
    if override.strip():
        major, minor, patch = parse_version(override)
        return f"{major}.{minor}.{patch}"
    major, minor, patch = parse_version(prev_tag)
    has_breaking = any(c["breaking"] for c in commits)
    has_feat = any(c["type"] == "feat" for c in commits)
    if has_breaking:
        if major >= 1:
            return f"{major + 1}.0.0"
        return f"0.{minor + 1}.0"
    if has_feat and major >= 1:
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def build_summary(commits: list[dict[str, object]], next_tag: str) -> str:
    grouped: dict[str, list[dict[str, object]]] = {t: [] for t in TYPE_ORDER}
    for commit in commits:
        grouped[str(commit["type"])].append(commit)

    highlights: list[str] = []
    for key, label in [
        ("feat", "feature"),
        ("fix", "fix"),
        ("perf", "performance improvement"),
        ("build", "build/toolchain update"),
        ("refactor", "refactor"),
        ("ci", "CI update"),
    ]:
        count = len(grouped[key])
        if count == 1:
            highlights.append(f"1 {label}")
        elif count > 1:
            plural = f"{label}es" if label.endswith("x") else f"{label}s"
            highlights.append(f"{count} {plural}")

    lead_items = grouped["feat"] or grouped["fix"] or grouped["build"] or commits
    lead_descs = [str(c["desc"]) for c in lead_items[:3]]
    lead_text = "; ".join(lead_descs)

    if highlights:
        counts_text = ", ".join(highlights)
        return f"Release {next_tag} includes {counts_text}: {lead_text}."
    return f"Release {next_tag} includes {len(commits)} change(s): {lead_text}."


def format_release_notes(
    prev_tag: str,
    next_tag: str,
    repo_slug: str,
    commits: list[dict[str, object]],
) -> str:
    grouped: dict[str, list[dict[str, object]]] = {t: [] for t in TYPE_ORDER}
    for commit in commits:
        grouped[str(commit["type"])].append(commit)

    lines: list[str] = [build_summary(commits, next_tag), ""]
    for ctype in TYPE_ORDER:
        items = grouped[ctype]
        if not items:
            continue
        lines.append(f"{ctype}:")
        for c in items:
            scope = f"**{c['scope']}:** " if c["scope"] else ""
            link = f"[`{c['short']}`](https://github.com/{repo_slug}/commit/{c['full']})"
            lines.append(f"- {scope}{c['desc']} ({link})")
        lines.append("")

    compare_url = f"https://github.com/{repo_slug}/compare/{prev_tag}...{next_tag}"
    lines.append(f"**Full Changelog**: [`{prev_tag}...{next_tag}`]({compare_url})")
    return "\n".join(lines).strip() + "\n"


def replace_once(path: Path, pattern: str, replacement: str) -> None:
    text = path.read_text(encoding="utf-8")
    updated, count = re.subn(pattern, replacement, text, count=1, flags=re.MULTILINE)
    if count != 1:
        raise RuntimeError(f"expected 1 match for {pattern!r} in {path}, found {count}")
    path.write_text(updated, encoding="utf-8")


def bump_version_files(version: str) -> None:
    replace_once(
        ROOT / "compiler/jolt.json",
        r'^(\s*"version"\s*:\s*")[^"]+(")',
        rf"\g<1>{version}\g<2>",
    )
    replace_once(
        ROOT / "lib/core/jolt.json",
        r'^(\s*"version"\s*:\s*")[^"]+(")',
        rf"\g<1>{version}\g<2>",
    )
    replace_once(
        ROOT / "compiler/cli/main.jt",
        r'^(const VERSION\s*=\s*")[^"]+(";)',
        rf"\g<1>{version}\g<2>",
    )
    replace_once(
        ROOT / "compiler/lsp/server.jt",
        r'^(const SERVER_VERSION:\s*string\s*=\s*")[^"]+(";)',
        rf"\g<1>{version}\g<2>",
    )
    replace_once(
        ROOT / "editors/vscode/package.json",
        r'^(\s*"version"\s*:\s*")[^"]+(")',
        rf"\g<1>{version}\g<2>",
    )


def update_changelog(next_tag: str, notes: str) -> None:
    changelog_path = ROOT / "CHANGELOG.md"
    text = changelog_path.read_text(encoding="utf-8")
    heading = f"## {next_tag}\n\n"
    section = f"{heading}{notes.strip()}\n\n"
    existing = re.search(
        rf"^## {re.escape(next_tag)}\s*\n.*?(?=^## v\d+\.\d+\.\d+\s*$|\Z)",
        text,
        flags=re.MULTILINE | re.DOTALL,
    )
    if existing:
        updated = text[: existing.start()] + section + text[existing.end() :]
        changelog_path.write_text(updated, encoding="utf-8")
        return
    marker = re.search(r"^## v\d+\.\d+\.\d+\s*$", text, flags=re.MULTILINE)
    if not marker:
        raise RuntimeError("could not find existing release heading in CHANGELOG.md")
    updated = text[: marker.start()] + section + text[marker.start() :]
    changelog_path.write_text(updated, encoding="utf-8")


def upsert_release_pr(next_tag: str, notes: str) -> None:
    title = f"chore(release): {next_tag}"
    pr_body = (
        f"Automated release PR for **{next_tag}**.\n\n"
        f"Merging this PR into `{BASE_BRANCH}` will build, test, and package "
        f"standalone bundled-LLVM archives for Linux (`x86_64`, `arm64`), "
        f"macOS (`arm64`), and Windows (`x86_64`), and then tag `{next_tag}` "
        f"and publish the GitHub Release once every platform succeeds.\n\n"
        f"You can edit the summary paragraph in `CHANGELOG.md` on `{RELEASE_BRANCH}` before merging.\n\n"
        f"---\n\n"
        f"{notes.strip()}\n"
    )

    run(["git", "config", "user.name", "github-actions[bot]"])
    run(["git", "config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com"])
    run(["git", "checkout", "-B", RELEASE_BRANCH])
    run(
        [
            "git",
            "add",
            "compiler/jolt.json",
            "lib/core/jolt.json",
            "compiler/cli/main.jt",
            "compiler/lsp/server.jt",
            "editors/vscode/package.json",
            "CHANGELOG.md",
        ]
    )
    run(["git", "commit", "-m", title])
    run(["git", "push", "--force", "origin", RELEASE_BRANCH], capture=False)

    existing = run(
        [
            "gh",
            "pr",
            "list",
            "--head",
            RELEASE_BRANCH,
            "--base",
            BASE_BRANCH,
            "--state",
            "open",
            "--json",
            "number",
            "--jq",
            ".[0].number // empty",
        ]
    ).stdout.strip()

    if existing:
        run(
            [
                "gh",
                "pr",
                "edit",
                existing,
                "--title",
                title,
                "--body",
                pr_body,
            ],
            capture=False,
        )
        print(f"Updated Release PR #{existing}: {title}")
    else:
        run(
            [
                "gh",
                "pr",
                "create",
                "--base",
                BASE_BRANCH,
                "--head",
                RELEASE_BRANCH,
                "--title",
                title,
                "--body",
                pr_body,
            ],
            capture=False,
        )
        print(f"Created Release PR: {title}")


RELEASABLE_PREFIXES = ("compiler/", "lib/", "editors/", "scripts/")
RELEASABLE_FILES = {"Makefile"}


def has_releasable_changes(prev_tag: str) -> bool:
    out = run(["git", "diff", "--name-only", f"{prev_tag}..HEAD"]).stdout
    for raw in out.splitlines():
        path = raw.strip()
        if not path:
            continue
        if path in RELEASABLE_FILES or path.startswith(RELEASABLE_PREFIXES):
            return True
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description="Create or update the automated Release PR.")
    parser.add_argument("--version", default="", help="Optional version override (e.g. 0.9.0)")
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the computed version and release notes without editing files or pushing",
    )
    args = parser.parse_args()

    head_subject = run(["git", "log", "-1", "--format=%s"]).stdout.strip()
    is_release_merge = re.match(
        rf"^Merge pull request #\d+ from [^/]+/{re.escape(RELEASE_BRANCH)}$",
        head_subject,
    )
    if (RELEASE_SUBJECT_RE.match(head_subject) or is_release_merge) and not args.version:
        print(f"HEAD is already a release commit ({head_subject}); nothing to do.")
        return 0

    prev_tag = latest_release_tag()
    commits = collect_commits(prev_tag)
    if not commits:
        print(f"No unreleased commits since {prev_tag}; nothing to do.")
        return 0

    if not args.version and not has_releasable_changes(prev_tag):
        print(f"No releasable compiler/stdlib/toolchain changes since {prev_tag}; skipping Release PR.")
        return 0

    repo_slug = detect_repo_slug()
    next_version = compute_next_version(prev_tag, commits, args.version)
    next_tag = f"v{next_version}"
    notes = format_release_notes(prev_tag, next_tag, repo_slug, commits)

    if args.dry_run:
        print(f"Previous tag: {prev_tag}")
        print(f"Next release: {next_tag} ({len(commits)} commit(s))")
        print("-" * 60)
        print(f"## {next_tag}\n\n{notes}", end="")
        return 0

    bump_version_files(next_version)
    update_changelog(next_tag, notes)
    upsert_release_pr(next_tag, notes)
    return 0


if __name__ == "__main__":
    sys.exit(main())
