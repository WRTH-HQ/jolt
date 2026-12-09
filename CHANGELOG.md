# Releases

Each release is the git tag of the same name. The newest is first. The
version numbers are explained in [the roadmap](docs/roadmap.md#versions).

## v0.0.3

Jolt code is coloured in editors. A TextMate grammar and a VS Code
extension live in `editors/vscode`, and GitHub colours `.jolt` files as
TypeScript. This is the last part of the syntax milestone.

feat:
- add syntax highlighting: TextMate grammar and VS Code extension (87fa6aa)

## v0.0.2

The code samples in the documents are now tests. Every `ts` block in
`README.md` and `docs/` must be read by the parser and laid out by the
formatter, so the documents and the compiler cannot drift apart.

test:
- run every code sample in the docs (4b54ce8)

## v0.0.1

`jolt fmt` rewrites a file in the one standard layout, and
`jolt fmt --check` lists the files it would change. The formatter reads its
own output back, so it refuses a file rather than lose a comment or change
what the program means.

feat:
- add jolt fmt and jolt fmt --check (ec60822)

fix:
- word comment-not-kept for any position (08779fd)

refactor:
- record where fields, properties, enum members and cases are written (8b0cd65)

chore:
- make every piece of progress a release (4e7d0a3)

## v0.0.0

The first release. The `jolt` tool reads the grammar in the documents and
`jolt check` reports syntax errors, each with its name, its place in the
file and a fix where there is one.

feat:
- add lexer, parser and jolt check (a5049e5)

docs:
- record state of syntax work (d217614)
