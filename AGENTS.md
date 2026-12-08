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
- Release notes for a version tag (`v0.M.R`, see `docs/roadmap.md`) are one
  line per change in the same style, grouped by type.
