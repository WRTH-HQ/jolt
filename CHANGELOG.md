# Releases

Each release is the git tag of the same name. The newest is first. The
version numbers are explained in [the roadmap](docs/roadmap.md#versions).

## v0.0.3

feat:
- add TextMate grammar and VS Code extension in editors/vscode
- colour .jolt files as TypeScript on GitHub

refactor:
- list keywords in one table

test:
- check the editor grammar names every keyword

## v0.0.2

test:
- run every code sample in README.md and docs/ through parser and formatter

docs:
- record the state of the formatter and doc sample tests

## v0.0.1

feat:
- add `jolt fmt`: one layout, no options
- add `jolt fmt --check`, listing the files that would change
- refuse a file whose comment cannot be kept (`comment-not-kept`)
- refuse a file whose new layout would read as a different program

fix:
- word `comment-not-kept` for any position

refactor:
- record where fields, properties, enum members and cases are written

test:
- add layout tests for the formatter

docs:
- describe the layout under projects #formatting
- make every piece of progress a release, with notes in this file

## v0.0.0

feat:
- add lexer and parser for the grammar in docs
- add `jolt check`, reporting syntax errors
- report errors in the roadmap message format

test:
- add Jolt programs per doc rule
- add reading rules checked against bracketed forms

docs:
- record state of syntax work
