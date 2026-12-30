# Instructions for agents

## Jolt style

The compiler, runtime, and standard library are written in Jolt (`.jt`):

- Functions, methods, and variables use `camelCase`.
- Types, classes, interfaces, and enums use `PascalCase`.
- `snake_case` is reserved for `@extern("C")` C-ABI boundary symbols
  (`jolt_*`, POSIX, and LLVM C API names) and C-ABI string literals.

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

## Documentation

Before writing or updating documentation, read
[`.agents/skills/documentation-writer/SKILL.md`](.agents/skills/documentation-writer/SKILL.md)
and follow its Diátaxis structure and workflow.

## Commits and releases

Before writing a commit message, a tag message or release notes, read
[`.agents/skills/caveman-commit/SKILL.md`](.agents/skills/caveman-commit/SKILL.md)
and follow its message rules. In this repository:

- You make the commit yourself, with a message written to those rules.
  A single feature or milestone may span multiple focused commits, pushed
  to `main` without cutting a release each time.
- Do **not** cut a release or tag for a single small fix, doc tweak,
  chore, or partial step. Cut a release only when:
  - A major feature or milestone stage is complete, tested, and documented.
  - Multiple small fixes have accumulated and should be grouped together
    (for example, before starting a large change).
  - The project owner explicitly asks for a release.
- When cutting a release, either merge the automated Release PR opened on
  `main` (by `.github/workflows/release-pr.yml`) or follow four steps:
  1. Raise the version in `VERSION` to the next `0.M.R` (see
     `docs/explanation/architecture-and-roadmap.md`) and run `make sync-version` to update
     `compiler/jolt.json`, `lib/core/jolt.json`, and
     `editors/vscode/package.json`.
  2. Add the release notes at the top of `CHANGELOG.md`, in two parts:
     - A description: two or three plain sentences on what the release
       adds and what can be done with it that could not be done before.
     - Every commit since the last release, one line each in the same
       style, grouped by type, with a clickable GitHub commit link at the
       end:
       `- add jolt fmt ([`ec60822`](https://github.com/WRTH-HQ/jolt/commit/ec60822))`.
       Include a trailing `**Full Changelog**` compare link. No commit is left out.
  3. Commit as `chore(release): v0.M.R`.
  4. Push to `main`. The `Build and publish release artifacts` workflow
     (`.github/workflows/release.yml`) builds, tests, and packages all
     platforms first, then tags that commit `v0.M.R` (with the notes as
     the tag's message) and publishes the GitHub Release only after every
     platform succeeds. Do not make the tag yourself. Check with
     `git ls-remote --tags origin` that it appeared, and say so in your
     report if it did not.
