---
name: rust-guide
description: Rust style rules for this repository, from Google's Rust Style Guide. Use when writing, changing or reviewing any Rust code.
---

# Rust guide

All Rust in this repository follows Google's Rust Style Guide. The full text
is in [`rustguide.md`](rustguide.md), copied unchanged from the commit named
under [Source](#source).

## Steps

1. Find what you are about to touch in the table below and read those
   sections of `rustguide.md`. Read the whole guide once before the first
   Rust change of a session.
2. Write or review the code against those sections and against
   [In this repository](#in-this-repository).
3. Done when `cargo fmt --check` and `cargo clippy` are clean, and every
   rule in the sections you read holds or its exception is stated where the
   code departs from it.

| Working on | Section of `rustguide.md` |
| ---------- | ------------------------- |
| Modules, files, `use` lines | Code organization |
| Function signatures, `Option` / `Result` / `panic!` | Function inputs and outputs |
| Ownership, `Rc` / `Arc`, `.clone()` | Ownership and borrowing |
| Structs, enums, newtypes | Types |
| Traits, `derive`, generics or `dyn` | Traits |
| Names of anything | Naming |
| Doc comments | When and how to write documentation |
| `unsafe`, `#[non_exhaustive]`, `#[must_use]`, getters and setters | Other Rust features |
| Function bodies: `match`, `unwrap` / `expect`, `assert!`, iterator chains, string building | Implementation concerns |
| Macros | Macros |
| Threads, locks | Concurrency |

## In this repository

The guide leaves some choices to each codebase. These are Jolt's.

- **Untagged rules apply. Tagged rules are for other codebases.** A heading
  or bullet marked `[chrome]`, `[Fuchsia]`, `Android` or google3 describes
  that codebase. Where one of them names a tool or layout, Jolt uses the
  ordinary Cargo one: the conventional Cargo directory layout, plain `use`,
  and `#[test]`.
- **Formatting is `cargo fmt` on the stable toolchain** with
  `max_width = 100` in `rustfmt.toml`. The guide's other formatting options
  need nightly; follow them by hand, the one-module-per-`use` rule included.
- **The `jolt` compiler is application code**, so the API-design rules are
  strong recommendations and simple, direct code wins over reusable code. A
  crate written to be used by other programs, such as the runtime library,
  is library code, and there the API rules are binding.
- **Reading the guide's vocabulary here:** a "CL" is a pull request, "the
  reviewer" is the project owner, and an "LSC" is any change made by tooling
  across the whole repository.
- **Tests of the Jolt language are Jolt programs**, each marked "must be
  accepted" or "must be rejected". `#[test]` is for the compiler's own
  internals. See `docs/roadmap.md`.
- **Compiler data structures** follow "Compiler structure" in
  `docs/decisions.md`: syntax trees and graphs live in arrays and refer to
  each other by index. That decision wins where it and the guide differ.

## Source

- Document: Google's Rust Style Guide, `rustguide.md` in
  <https://github.com/google/styleguide>.
- Version: commit `fdbfa1336302cd92bdb7e621a5b1a711afb52be6`.
- Licence: CC BY 3.0, <https://creativecommons.org/licenses/by/3.0/>. Code
  samples: Apache 2.0. The copy here is unchanged. It keeps that licence and
  is not covered by this repository's MIT licence.
- To update: replace `rustguide.md` with a newer commit's file, change the
  commit above, and re-check "In this repository" against any new tagged
  rules.
