# Objects, interfaces, classes and generics

Jolt stores structured data inline by default, without hidden heap headers or garbage-collector metadata. This chapter explains plain objects, interfaces, classes, deterministic cleanup, value equality, and generics.

## Objects

Both `type` and `interface` declare structural object types with a fixed set of named fields:

```ts
type Point = { x: number; y: number };

interface User {
  name: string;
  age: number;
  nickname: string?;
  readonly id: u64;
}

const p: Point = { x: 1, y: 2 };
const u: User = { name: "ada", age: 36, id: 1 };
```

### Fields, layout, and structural typing

Every field listed in an object type must be supplied when creating a value, except `T?` fields, which default to `null`. Fields cannot be added or deleted after creation. Read and write fields with `.` (`p.x`, `p.x = 3`, `p.x += 1`); `readonly` fields can only be set at construction time.

Plain objects are stored inline with no heap allocation of their own: a `Point[]` of 1000 elements is a single contiguous 16,000-byte array. Two plain object types with the same field names, field types, and `readonly` modifiers are the exact same type regardless of alias name or field declaration order.

An object literal created where a target type is expected is checked field by field against that type (`{ x: 1 }` for `{ x: i32 }` types `x` as `i32`). Without a target type, the object's type is inferred from its field values, with whole-number literals typed as `number`. `{ x, y }` is shorthand for `{ x: x, y: y }`.

A field typed with a literal (`true`, `false`, a single string literal, or a whole number from `0` to `4294967295`) always holds that literal and cannot be reassigned; this is how [discriminated unions](types.md#union-types) distinguish variants.

### Nested objects, destructuring, and spread

Nested plain objects are stored inline inside their parent. An optional self-referential field (`next: Node?`) is boxed on the heap automatically and freed deterministically when its owner leaves scope. When a recursive `T?` value does not escape the current function, the compiler promotes it to the stack; when a uniquely owned recursive box is reassigned or returned after mutation, the compiler reuses its existing heap slot in place instead of allocating and freeing. Direct non-optional self-containment (`type Bad = { next: Bad }`) is rejected as an infinite type.

Destructuring an existing variable borrows its fields, while destructuring an owned call result binds owned variables (`const [user, orders] = await Promise.all([...])`).

Object spread (`{ ...a, x: 2 }`) and rest patterns (`const { id, ...rest } = user`) copy copied-type fields (`number`, `string`, `boolean`) and move owned fields. If any field moves, the source variable is consumed; spread a `.clone()` to keep the original. See [ownership](ownership.md).

### Printing

`console.log` prints any value on a single line in a fixed format:

```ts
type User = { name: string; age: number; nickname: string? };

const user: User = { name: "ada", age: 36 };
console.log(user);
console.log("user", user, 1);
console.log([1, 2, 3], ["a"]);
```

| Value kind | Format |
| --- | --- |
| Top-level `string` | Raw text |
| Nested `string` | Quoted with `"`, escaping `\"`, `\\`, `\n`, `\t`, `\r`, and control characters as `\u{...}` |
| Plain object | `{ name: value, ... }` (or `{}`), fields in declared type order |
| Class instance | `Point { x: 1, y: 2 }` (or `Point {}`), including private fields |
| Array or [view](types.md#a-part-of-an-array-is-a-view) | `[a, b, c]` (or `[]`) |
| `Map` / `Set` | `Map { "a" => 1 }` (`Map {}`), `Set { 1, 2 }` (`Set {}`) in insertion order |
| `Result` / `T?` | `Ok(value)`, `Ok()`, `Err(error)`, `null` |

All arguments to `console.log` are evaluated before printing starts, so `console.log(user, rename(user))` prints `user` after `rename(user)` runs.

### Passing an object with extra fields

A function parameter typed with a smaller plain object shape accepts any object or class instance that has at least those public fields. The compiler specializes the function per concrete argument type at zero run-time cost:

```ts
function label(x: { name: string }): string {
  return x.name.toUpperCase();
}

label(u);
const small: { name: string } = u;          // error: would drop fields
const fixed: { name: string } = { name: u.name };
```

Field types must match exactly (`{ kind: string }` does not accept `{ kind: "circle" | "square" }`, and `{ nick: string? }` does not accept `{ nick: string }`), preventing the function from writing an incompatible value into the caller's field. The function may read or mutate the fields, but cannot store or return the argument under the smaller shape.

## Interfaces with methods

An interface declares required public fields and methods. Any class with matching public fields and methods satisfies the interface; `implements` is optional and verified at compile time. Interfaces may extend other interfaces (`interface Solid extends Shape`).

```ts
interface Shape {
  area(): number;
}

class Circle implements Shape {
  constructor(public radius: number) {}
  area(): number { return Math.PI * this.radius ** 2; }
}

class Square {
  constructor(public side: number) {}
  area(): number { return this.side ** 2; }
}

function describe(s: Shape): string {
  return `area ${s.area().toFixed(2)}`;
}

describe(new Circle(2));
describe(new Square(3));
```

### Static specialization vs dynamic dispatch

Passing a concrete class to a function taking an interface parameter (`describe(new Circle(2))`) specializes the function statically with no heap allocation and no indirect call.

When you store mixed classes in a variable, field, array, optional, or return value typed with the interface, the compiler builds a `{ data, vtable }` fat pointer. Local interface values and borrowed interface arguments that do not escape the current function are promoted to the stack with zero heap allocation; escaping interface values are boxed on the heap and freed deterministically when their owner ends:

```ts
const shapes: Shape[] = [new Circle(1), new Square(2)];
for (const s of shapes) console.log(s.area());
```

When the set of classes is closed, a union (`Circle | Square`) avoids heap allocation and allows exhaustive `switch` / `instanceof` checks.

### Receiver and argument ownership in interfaces

Interface method signatures specify ownership behavior when needed:

- `scale(mut this, by: number)` declares that the method mutates `this`.
- `close(own this)` declares that the method consumes `this`.
- Without `mut this` or `own this`, an interface method is read-only on `this`.
- Parameters may be marked `mut` or `own`, and borrowed return values marked `ref`; see [ownership](ownership.md).

A class method satisfies an interface method only if it does no more than the interface allows.

## Classes

A class defines a nominal type with fields, a constructor, methods, getters, setters, `static` members, `private` visibility, `readonly` fields, and optional `implements` clauses:

```ts
class Counter {
  private count = 0;

  get value(): number { return this.count; }
  bump(): void { this.count += 1; }
}

const c = new Counter();
c.bump();
```

### Identity, layout, and composition

Two classes with the same fields are distinct types, and a class instance is not interchangeable with a plain object of the same shape. Like plain objects, class instances are stored inline (`new Counter()` does not allocate on the heap).

Classes do not support class inheritance (`extends` between classes). Share behavior through interfaces and composition (storing one value inside another), which keeps memory layout and ownership predictable.

### Constructors, visibility, and static members

- **Definite field initialization.** A constructor must initialize every field without a default initializer (or `T?`, which defaults to `null`) before reading `this`, calling a method on `this`, or passing `this` to a function. A class without a constructor can be constructed with `new Name()` if every field has a default or is optional. `readonly` fields can only be set in their declaration or constructor.
- **Parameter properties.** Prefixing a constructor parameter with `public`, `private`, or `readonly` declares a field and initializes it before the constructor body runs; read it via `this.name`.
- **Access control and accessors.** `private` fields and methods are accessible only inside methods of the same class (and closures within them). Getters run on read, setters run on assignment (returning no value), and a getter without a setter is read-only.
- **Static members.** `static` fields follow the module-level `const` rules (compile-time constant and deeply read-only). `static` methods have no restrictions.

### Deterministic cleanup (`[Symbol.dispose]`)

A class managing a system resource (such as an open file or temporary path) defines `[Symbol.dispose](): void`. The compiler invokes it automatically whenever an owned instance goes out of scope:

```ts
class TempFile {
  constructor(public path: string) {}
  [Symbol.dispose](): void { fs.remove(this.path) catch {}; }
}

function work(): void {
  const tmp = new TempFile("/tmp/scratch");
  fill(tmp.path);
}
```

#### When cleanup runs

- At block exit and on every early exit (`return`, `break`, `continue`, and early returns from `try`), in reverse declaration order.
- At the end of a statement for unnamed temporaries (`send(new TempFile(path))`).
- On reassignment (including assigning `null` to a `T?`), after evaluating the new value.
- Moving or returning an instance transfers cleanup responsibility to the new owner; owned fields are cleaned up in declaration order after the enclosing class's own `[Symbol.dispose]()`.
- `panic`, runtime bugs, and `exit` terminate the process immediately without running cleanups.

#### Safety rules for cleanup

- **Compiler-invoked only.** Calling `tmp[Symbol.dispose]()` directly is a compile error. End the scope or move the value into a consuming function to release early.
- **No moves out of `this`.** `[Symbol.dispose]()` may mutate `this`, but cannot move `this` or move fields out of `this`.
- **Infallible.** `[Symbol.dispose]()` takes no parameters and returns `void`; handle any `Result` inside it.
- **No implicit cloning or destructuring.** Disposable classes do not receive an automatic `.clone()`, cannot be spread, and cannot have fields moved out.
- **Mutually exclusive with `@linear`.** When a resource must be explicitly consumed (such as a transaction requiring `commit` or `rollback`) rather than silently closed on scope exit, mark the class `@linear` instead of defining `[Symbol.dispose]()`; see [ownership](ownership.md#mustuse-and-linear).

## Equality

`===` and `!==` compare values by contents at every depth. `==` and `!=` do not exist.

```ts
const a: Point = { x: 1, y: 2 };
const b: Point = { x: 1, y: 2 };
a === b;
```

- **Objects, arrays, and views.** Objects are equal when all fields are equal. Arrays and [views](types.md#a-part-of-an-array-is-a-view) are equal when they have the same length and equal elements at every depth.
- **Contextual typing.** `names === []` infers `[]` from `names`, and `p === { x: 1, y: 2 }` checks the literal against `p`'s type (with omitted `T?` fields defaulting to `null`).
- **`switch`, `Map`, and `Set`.** [`switch`](basics.md#switch) compares cases with `===`, and `Map` keys / `Set` members match by contents (`{ x: 1, y: 2 }` equals another `{ x: 1, y: 2 }`).
- **`Shared<T>` and functions.** `Shared<T>` handles compare equal when they reference the same shared cell. Functions cannot be compared.

## Generics

Functions, classes, type aliases, and interfaces can take type parameters, optionally constrained with `extends`:

```ts
function contains<T extends Equatable>(items: T[], target: T): boolean {
  for (const item of items) {
    if (item === target) return true;
  }
  return false;
}

class Stack<T> {
  private items: T[] = [];
  push(item: T): void { this.items.push(item); }
  pop(): T? { return this.items.pop(); }
}

const s = new Stack<i32>();
```

### Monomorphization, constraints, and inference

The compiler monomorphizes generics per concrete type (`Stack<i32>` and `Stack<User>` compile to specialized machine code with exact inline layouts and no boxing) and infers ownership modes per instantiation.

Inside generic code, a value of type `T` is treated as owned (moved or borrowed, never implicitly copied) unless constrained to a copied type. Generic bodies may only use operations guaranteed by their `extends` constraint (`Equatable` for `===`, `Comparable` for `<`/`>`, or the fields and methods of an interface/object constraint). Unconstrained `T` values can be moved, borrowed, stored, and returned.

Calls (`identity(5)`) and constructors (`new Stack(items)`) infer type arguments from arguments (defaulting whole-number literals to `number`). Pass explicit type arguments (`make<string>()`, `new Stack<i32>()`) when inference has no argument to inspect. Default type arguments and the built-in utility types `Partial`, `Pick`, `Omit`, and `Readonly` are also supported.

### Built-in interfaces

Constrain a type parameter with one of Jolt's built-in interfaces to require a capability:

```ts
function largest<T extends Comparable>(first: T, second: T): boolean {
  return first > second;
}

largest(3, 7);
largest(ann, ben);               // error: a `User` is no number and no string
new Map<() => void, number>();   // error: the key of a `Map` extends `Hashable`
```

| Interface | Provides | Implemented by |
| --- | --- | --- |
| `Copy` | Copied on assignment | Numbers, `boolean`, `string`, `null`, `Shared<T>`, `Weak<T>`, `Channel<T>`, `Handle<T>`, `StringPos`, `Pointer<T>` |
| `Clone` | `.clone()` | Any type whose fields implement `Clone`, except disposable classes |
| `Equatable` | `===` and `!==` | Any type whose fields implement `Equatable` |
| `Comparable` | `<`, `>`, `<=`, `>=`, `===` | Numbers, `string`, and classes implementing it |
| `Hashable` | `Map` / `Set` keys, `===` | Any type whose fields implement `Hashable` |
| `Disposable` | Deterministic cleanup | Classes defining `[Symbol.dispose]()` |
| `Error` | Standard error shape | Classes with `message: string` |
