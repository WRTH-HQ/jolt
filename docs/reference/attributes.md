# Attributes & Modifiers

This page specifies every compile-time `@attribute`, ownership parameter/return modifier, and member visibility modifier in Jolt.

## Attribute summary

| Attribute | Arguments | Valid targets | Effect |
| --- | --- | --- | --- |
| `@layout("C")` | `"C"` (required) | `type` (object alias), `class` | Preserves declared field order and C ABI alignment/padding; makes type nominal |
| `@packed` | None | `type` (object alias), `class` | Removes all padding between fields (alignment 1); makes type nominal; fields are copy-only |
| `@align(N)` | Power-of-two integer `N` | `type` (object alias), `class` | Raises minimum type alignment to `N` bytes; makes type nominal |
| `@extern("C")` | `"C"` (required) | `declare function`, `export function`, top-level `function` | Uses C ABI calling convention without name mangling |
| `@target(...)` | One or more OS/CPU condition strings | Top-level declarations, `import`, `export { ... }` | Conditional compilation for matching target platforms |
| `@mustUse` | Optional reason string | `function`, `class`, `type`, `interface`, `enum`, class/interface methods | Warns (`must-use`) when a return value or value of the type is discarded |
| `@linear` | None | `class` | Compile error (`unused-linear`) unless instance is explicitly consumed (e.g. via `own this` method) |
| `@deprecated` | Optional reason string | Top-level declarations, class/interface members | Emits deprecation warning in `jolt check`, `jolt lint`, and `jolt lsp` |

## Layout attributes

### `@layout("C")`

Disables compiler field reordering and lays out fields in declaration order using the target platform's C struct ABI alignment and padding rules.

- Valid on object `type` aliases and `class` declarations.
- Can be combined with `@align(N)` or `@packed`.
- Creates a distinct nominal type: a plain `{ a: i32; b: i32 }` is not interchangeable with a `@layout("C")` type of the same fields.

### `@packed`

Sets alignment to 1 byte and removes all padding between fields.

- Takes no arguments.
- Fields of a `@packed` type are copied in and out on read and write.
- Taking a mutable borrow (`mut`), passing a field to a mutating parameter, or taking `Pointer.of(x.field)` on a `@packed` field is a compile error because the field may be unaligned.

### `@align(N)`

Raises the minimum alignment of a `type` or `class` to `N` bytes, where `N` must be a positive power of two (such as `8`, `16`, `64`, or `128`).

```ts
@layout("C")
@align(64)
type CacheLine = {
  counter: u64;
};

@packed
type WireHeader = {
  kind: u8;
  length: u32;
};
```

## Foreign function interface (`@extern("C")`)

- On `declare function`: declares an external C symbol. Calling it requires an `unsafe` expression or block and `"unsafe": true` in `jolt.json` (or `"allow": ["unsafe"]` for dependencies).
- On `export function` (or top-level `function`): exports a Jolt function with the C ABI and unmangled symbol name.
- Cannot be used on `async` or generic functions.
- Allowed parameter and return types: numeric primitives, `boolean`, `Pointer<T>`, `Pointer<T>?`, plain C-compatible structs (`@layout("C")`, `@packed`, `@align`), and `void` (return only). See [Low-Level & C ABI](low-level.md).

## Conditional compilation (`@target`)

`@target(...)` includes or excludes top-level declarations, `import` statements, and `export { ... }` lists based on the compilation target (`--target <triple>` or host target).

### Valid target names

| Dimension | Valid strings (prefix with `!` to negate) |
| --- | --- |
| Operating system | `"linux"`, `"macos"`, `"windows"`, `"android"`, `"ios"`, `"unix"` (any non-Windows OS) |
| CPU architecture | `"x86_64"`, `"aarch64"` |

### Matching logic

- Inside a single `@target(...)`: positive OS names are ORed; positive CPU names are ORed; negated names are ANDed; OS and CPU groups are ANDed together.
- Multiple `@target(...)` attributes on the same item are ANDed.
- All branches are parsed, validated for known target names, and formatted by `jolt fmt` on every host. Inactive items and imports are stripped before module loading and type checking.

```ts
@target("macos", "ios", "aarch64")
const CACHE_LINE: usize = 128;

@target("!macos", "!ios")
const CACHE_LINE: usize = 64;
```

## Resource and API lint attributes

### `@mustUse`

Syntax: `@mustUse` or `@mustUse("reason")`.

- Valid on `function`, `class`, `type`, `interface`, `enum`, and class or interface methods (not fields).
- Discarding a call result from a `@mustUse` function/method, or any expression whose type is marked `@mustUse`, emits a `must-use` warning.
- Explicit discard: bind the result to `_` (`const _ = expr;`, repeatable in the same scope) or any `_`-prefixed name (`const _ignored = expr;`).

### `@linear`

Syntax: `@linear` (takes no arguments; valid on `class` declarations only).

- Every instance of a `@linear` class must be explicitly consumed on every control-flow path (for example, by passing it to an `own this` method such as `tx.commit()` or `tx.rollback()`, returning it, or moving it into another owner).
- Leaving a `@linear` value unconsumed at scope exit, discarding it as a statement or via `const _`, or consuming it on only one branch (including early returns from `try`) is an `unused-linear` compile error.
- Mutually exclusive with `[Symbol.dispose]()`.

```ts
@linear
class Transaction {
  constructor(public id: u64) {}
  commit(own this): void {}
  rollback(own this): void {}
}
```

### `@deprecated`

Syntax: `@deprecated` or `@deprecated("reason")`.

- Valid on top-level declarations (`function`, `class`, `type`, `interface`, `enum`, `const`) and class/interface members (fields and methods).
- Referencing, calling, or importing a `@deprecated` symbol emits a warning in `jolt check`, `jolt lint`, and `jolt lsp`.

## Ownership and parameter modifiers

Jolt infers parameter, local, closure, and return ownership modes automatically from function bodies. Explicit modifiers are required only where no body exists (interfaces, function types, `declare function`), when returning an owned parameter instead of borrowing it, or when a library author wants to lock a public signature contract.

| Modifier | Position | Meaning |
| --- | --- | --- |
| *(none)* | Parameter / receiver | Read-only borrow (inferred to `mut` or `own` when body exists and unmarked) |
| `mut` | Parameter, `mut this`, closure type, view expression | Exclusive mutable borrow; caller retains ownership; cannot be stored/kept |
| `own` | Parameter, `own this`, closure type | Transfers ownership (move) into the callee; caller binding is consumed |
| `ref` | Return type (`: ref T`) | Return value borrows from non-`own` parameters (cannot return a newly created local) |

```ts
interface Sink {
  write(mut this, chunk: View<u8>): void;
  close(own this): void;
}

export function unwrap(own box: { value: string }): string {
  return box.value;
}
```

### Ownership mode rules

- Writing `mut` or `own` on a function with a body enforces that contract: the compiler checks the body does not exceed `mut` (cannot move out of a `mut` parameter) and callers always treat an `own` parameter as moved even if the body only reads it.
- On `Copy` types (`number`, `boolean`, `string`, handles), `mut`/`own` do not prevent the caller from continuing to use its copy.
- `mut`, `own`, and `ref` are contextual keywords: valid only before a parameter name, `this`, a function type, a view expression (`mut arr.slice(...)`), or a return type (`ref`).
- **Copying vs cloning:** Types implementing `Copy` copy implicitly on assignment and passing. Owned types implementing `Clone` require an explicit `.clone()` call to create an independent deep copy.

### Function type modes

| Type | Captured state | Call frequency | Concurrent calls |
| --- | --- | --- | --- |
| `(x: A) => B` | Read-only (default) | Any number of times | Yes (shared cheaply like `string` when kept) |
| `mut (x: A) => B` | Mutates captures | Any number of times (one at a time) | No |
| `own (x: A) => B` | Moves/consumes captures | At most once | No |

## Member and declaration modifiers

| Modifier | Applies to | Meaning |
| --- | --- | --- |
| `export` | Top-level declarations | Makes symbol importable by other modules |
| `public` | Class fields, methods, constructor parameters | Accessible outside the class (default for class members; required to create a public constructor parameter property) |
| `private` | Class fields, methods, constructor parameters | Accessible only within the same class |
| `readonly` | Object/interface/class fields, constructor parameters | Assignable only in declaration or constructor |
| `static` | Class fields and methods | Associated with the class rather than an instance (`static` fields follow module-level `const` rules) |
| `async` | Functions, methods, closures | Returns `Promise<T>` and permits `await` in the body |
| `declare` | `@extern("C")` functions | Declares an external symbol with no Jolt body |
