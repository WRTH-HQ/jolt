---
name: design
description: How the compiler's code is divided, into deep modules connected by queries, with one home for each piece of logic. Use before adding a module, function or type to the compiler, and when reviewing one.
---

# Design

The compiler is deep modules connected by queries. The decision and its
reasons are in
[`docs/explanation/architecture-and-roadmap.md`](../../../docs/explanation/architecture-and-roadmap.md#deep-modules-connected-by-queries).
This skill holds the working rules.

- **Deep module**: one responsibility, a small interface, a lot of work
  hidden behind it.
- **Query**: a function from a key to an answer, with the answer cached. It
  is how one module gets anything from another.
- **Home**: the one module that owns a rule of the language or a fact about
  the program.

## Before adding code

1. Say in one sentence what the new code answers: "the type of an
   expression", "whether this owner has been moved".
2. Search for its home. Look for the nouns of that sentence in query names,
   function names and type names. Done when you have found the home, or
   have read the public interface of every module and none of them answers
   it.
3. The answer exists: call its query. The home exists but lacks the answer:
   add it there.
4. Nothing covers it: put it in the module whose responsibility it falls
   under. Start a new module only when no existing responsibility covers
   it, and state the new one in a sentence at the top of the module.

## Rules

- **One home.** When two modules need the same answer, one owns it and the
  other asks. A duplicate is the same rule or the same fact written twice.
  Two short stretches of code that only look alike may stay.
- **Small interface.** A module's public items are its queries and the types
  in their signatures. Everything else is private. A new `pub` item has a
  caller in another module.
- **Ask through the query.** A module's tables and helpers stay private to
  it, and every other module gets its answers from the query.
- **A query is a plain function** with a cache table in its home module.
  The same key always gives the same answer. Keys are indexes into the
  compiler's arrays ("Compiler structure" in `docs/explanation/design-decisions.md`).
- **Errors are part of the answer.** A query returns the errors it found
  with its result, so a cached answer still carries them and each one is
  shown once.
- **The lexer and parser run straight through**: one file in, one tree out.
  Queries start after parsing.
- **A query that can reach itself is solved by its home as a group.** Modes
  of functions that call each other are the known case ("What the checker
  has to do" in `docs/explanation/memory-and-ownership.md`). Report any other cycle to the owner.

## Done when

- Each new answer that another module needs is a query in its home.
- Each rule of the language your change touches is written in one place.
- Each new `pub` item has a caller outside its module.
