# Instructions for agents

## Rust

Before writing, changing or reviewing any Rust code, read
[`.agents/skills/rust-guide/SKILL.md`](.agents/skills/rust-guide/SKILL.md)
and follow it. It holds the Rust style rules for this repository.

## Design

Before adding a module, function or type to the compiler, and when reviewing
one, read [`.agents/skills/design/SKILL.md`](.agents/skills/design/SKILL.md)
and follow it. It says where code belongs and how to find what already
exists, so nothing is implemented twice.

## Comments

Before writing or reviewing code in any language, tests included, read
[`.agents/skills/comments/SKILL.md`](.agents/skills/comments/SKILL.md) and
follow it. The default is no comment; it says which few earn their place.

## Tests

When a test fails, and before adding, editing or deleting any test, read
[`.agents/skills/test-guard/SKILL.md`](.agents/skills/test-guard/SKILL.md)
and follow it. It says when a test may change and when the compiler must.

## Commits and releases

Before writing a commit message, a tag message or release notes, read
[`.agents/skills/caveman-commit/SKILL.md`](.agents/skills/caveman-commit/SKILL.md)
and follow its message rules. In this repository:

- You make the commit yourself, with a message written to those rules.
- Every finished piece of progress is a release. Do not let work pile up
  for a later one. A release is four steps:
  1. Raise the version in `Cargo.toml` to the next `0.M.R` (see
     `docs/roadmap.md`).
  2. Add the release notes at the top of `CHANGELOG.md`, in two parts:
     - A description: two or three plain sentences on what the release
       adds and what can be done with it that could not be done before.
     - Every commit since the last release, one line each in the same
       style, grouped by type, with the commit's short ref at the end:
       `- add jolt fmt (ec60822)`. No commit is left out.
  3. Commit both as `chore(release): v0.M.R`.
  4. Push to `main`. The `Tag releases` workflow
     (`.github/workflows/tag-releases.yml`) then tags that commit
     `v0.M.R`, with the notes as the tag's message. Do not make the tag
     yourself. Check with `git ls-remote --tags origin` that it appeared,
     and say so in your report if it did not.
