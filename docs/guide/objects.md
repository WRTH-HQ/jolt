# Objects, interfaces, classes and generics

## Objects

`type` and `interface` both declare structural object types:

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

- **Fixed fields.** An object has exactly the fields listed in its type. Every field must be provided when creating the object except `T?` fields, which default to `null`. Fields cannot be added or deleted after creation.
- **Field access and `readonly`.** Read and write fields with `.` (`p.x`, `p.x = 3`, `p.x += 1`). A `readonly` field is set when the object is created and cannot be assigned afterward.
- **Contextual typing and shorthand.** An object literal created where a target type is expected is checked field by field against that type (`{ x: 1 }` for `{ x: i32 }` types `x` as `i32`). Without a target type, the object's type is inferred from its field values, with whole-number literals typed as `number`. `{ x, y }` is shorthand for `{ x: x, y: y }`.
- **Literal-typed fields.** A field whose type is `true`, `false`, a single string literal, or a whole number from `0` to `4294967295` always holds that literal value and cannot be reassigned. These fields act as discriminants in [unions of objects](types.md#union-types).
- **Inline layout.** Plain objects are stored inline without a heap header or separate allocation. A `Point[]` of 1000 elements is one contiguous block of 16,000 bytes.
- **Structural typing.** Two plain object types with the same field names, types, and `readonly` modifiers are the same type regardless of field order or alias name.
- **Nested and recursive objects.** Nested objects are stored inline inside their parent. An optional recursive field (`next: Node?`) is boxed on the heap automatically and freed deterministically when its owner goes out of scope. Direct non-optional self-containment (`type Bad = { next: Bad }`) is rejected as an infinite type.
- **Destructuring.** Destructuring an existing variable borrows its fields. Destructuring an owned call result binds owned variables (`const [user, orders] = await Promise.all([...])`).
- **Spread and rest.** `{ ...a, x: 2 }` and `const { id, ...rest } = user` copy copied-type fields (`number`, `string`, `boolean`) and move owned fields. If any field moves, the source variable is consumed; spread a `.clone()` to retain the original. See [ownership](ownership.md).
- **Field order in output.** `console.log` and JSON serialization write fields in the order declared by the type.

### Printing

`console.log` formats every value on a single line in a fixed format:

```ts
type User = { name: string; age: number; nickname: string? };

const user: User = { name: "ada", age: 36 };
console.log(user);
console.log("user", user, 1);
console.log([1, 2, 3], ["a"]);
```

- **Strings.** Printed as raw text at top level. Inside an object, array, `Map`, `Set`, or `Result`, strings are quoted with `"` and escape `\"`, `\\`, `\n`, `\t`, `\r`, and other control characters (`< 0x20` or `0x7f` to `0x9f`) as lowercase `\u{...}`.
- **Objects.** Formatted as `{ name: value, ... }` (or `{}` when empty). Non-identifier field names are quoted as strings.
- **Class instances.** Prefixed with the class name, such as `Point { x: 1, y: 2 }` or `Point {}`, including private fields.
- **Arrays and views.** Formatted as `[a, b, c]` or `[]`.
- **`Map` and `Set`.** Formatted in insertion order as `Map { "a" => 1, "b" => 2 }` (`Map {}`) and `Set { 1, 2 }` (`Set {}`).
- **`Result` and optionals.** Formatted as `Ok(value)`, `Ok()`, `Err(error)`, or `null`.
- **Evaluation order.** All arguments to `console.log` are evaluated before printing begins: in `console.log(user, rename(user))`, `rename(user)` runs before `user` is formatted.
- **Canonical field order.** Fields print in the order listed by the first matching type declaration in the file, or the first literal if unnamed.

### Passing an object with extra fields

A parameter typed with a smaller plain object shape accepts any object or class instance that has at least those public fields. The compiler specializes the function per concrete argument type at zero run-time cost:

```ts
function label(x: { name: string }): string {
  return x.name.toUpperCase();
}

label(u);
const small: { name: string } = u;          // error: would drop fields
const fixed: { name: string } = { name: u.name };
```

- **Exact field types.** Field types must match exactly: `{ kind: string }` does not accept `{ kind: "circle" | "square" }`, and `{ nick: string? }` does not accept `{ nick: string }`, preventing a function from writing an invalid value into the caller's field.
- **Borrow only.** The function may read or mutate the fields, but cannot store or return the argument under the smaller shape.

## Interfaces with methods

An interface declares required fields and methods. Any class that provides matching public fields and methods satisfies the interface; `implements` is optional and checked at compile time.

Method signatures include ownership behavior: an interface method may mark `mut this` (mutates the receiver), `own` (takes ownership of an argument or `this`), or `ref` (returns a borrow). See [ownership](ownership.md). A class method satisfies an interface method only if it does no more than the interface allows.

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

Mixed classes can be stored directly in variables, fields, or arrays typed with the interface:

```ts
const shapes: Shape[] = [new Circle(1), new Square(2)];
for (const s of shapes) console.log(s.area());
```

- **Static specialization for parameters.** Passing a concrete class to a function taking an interface parameter specializes the function statically with no heap allocation and no indirect call.
- **Dynamic dispatch for stored interface values.** Storing an interface value in a variable, field, array (`Shape[]`), optional, or return value boxes the concrete instance on the heap behind a two-word `{ data, vtable }` fat pointer and frees it deterministically when its owner ends.
- **Closed sets of classes.** When the set of types is fixed, a union (`Circle | Square`) avoids heap allocation and allows exhaustive `switch` / `instanceof` checks.
- **Explicit receiver modes.** Write `this` as the first parameter in a method signature to specify receiver mode: `scale(mut this, by: number)` mutates `this`, and `close(own this)` consumes `this`. Without either, an interface method is read-only on `this`. In class methods, writing receiver modes pins the contract; omitting them lets the compiler infer the mode from the body.
- **Interface inheritance.** `interface Solid extends Shape` inherits all fields and methods of `Shape` and adds its own.

## Classes

A class declares a nominal type with fields, constructors, methods, getters, setters, `static` members, `private` members, `readonly` fields, and optional `implements` clauses.

```ts
class Counter {
  private count = 0;

  get value(): number { return this.count; }
  bump(): void { this.count += 1; }
}

const c = new Counter();
c.bump();
```

- **Nominal identity.** Two classes with identical fields are distinct types, and a class instance is not interchangeable with a plain object of the same fields (though it may be passed to a parameter accepting a subset of its public fields).
- **Definite field initialization.** A constructor must initialize every field that does not have a default initializer (or `T?`, which defaults to `null`) before reading `this`, calling methods on `this`, or passing `this` to a function. A class without an explicit constructor can be constructed with `new Name()` if all fields have defaults or are optional. `readonly` fields can only be set in their declaration or constructor.
- **Constructor parameter properties.** Marking a constructor parameter `public`, `private`, or `readonly` declares a field and initializes it before the constructor body runs. Access it as `this.name` inside the constructor.
- **Access control.** `private` fields and methods are accessible only inside methods of the same class (and closures inside those methods).
- **Getters and setters.** Getters run on property read; setters run on property assignment (and return no value). A getter without a setter is read-only.
- **Static members.** `static` fields follow the module-level `const` rules: compile-time constant and deeply read-only. `static` methods have no restrictions.
- **Inline storage.** `new Counter()` does not allocate on the heap; the instance is stored inline in its local variable, enclosing struct, or array element.
- **Composition over inheritance.** Classes do not `extends` other classes. Share behavior using interfaces and composition (storing one value inside another), keeping object layout and ownership predictable.

### Deterministic cleanup (`[Symbol.dispose]`)

A class that owns a system resource (such as a file descriptor or temporary file) defines `[Symbol.dispose](): void`. The compiler calls it automatically on every scope exit:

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

When cleanup runs:

- **Scope exit.** Runs at the end of the declaring block and on `return`, `break`, `continue`, and early returns from `try`, in reverse declaration order (last declared, first disposed).
- **Temporaries.** An unnamed instance (`send(new TempFile(path))`) is disposed at the end of the statement that created it.
- **Reassignment.** Assigning a new value (or `null` to a `T?`) disposes the previous value after evaluating the new one.
- **Moves and returns.** Returning a value or moving it into another variable, field, or function transfers cleanup responsibility to the new owner.
- **Nested fields.** Owned fields are disposed in declaration order after the enclosing class's own `[Symbol.dispose]()`.
- **Abnormal termination.** `panic`, runtime bugs, and `exit` terminate the process immediately without running cleanups.

Rules guaranteeing cleanup runs exactly once:

- **Compiler-invoked only.** Calling `tmp[Symbol.dispose]()` manually is a compile error. End the scope or move the value into a consuming function to release early.
- **No moving out of `this`.** `[Symbol.dispose]()` may mutate `this`, but cannot move `this` or move fields out of `this`.
- **Infallible.** `[Symbol.dispose]()` takes no parameters and returns `void`; handle any `Result` inside it.
- **No implicit cloning or destructuring.** A disposable class does not receive an automatic `.clone()`, cannot be spread, and cannot have fields moved out of it.

## Equality

`===` and `!==` compare values by contents. `==` and `!=` do not exist.

```ts
const a: Point = { x: 1, y: 2 };
const b: Point = { x: 1, y: 2 };
a === b;
```

- **Structural value comparison.** Objects are equal when all fields are equal. Arrays and [views](types.md#a-part-of-an-array-is-a-view) are equal when they have the same length and equal elements at every depth.
- **Contextual typing on literals.** `names === []` infers `[]` from `names`, and `p === { x: 1, y: 2 }` checks the object literal against `p`'s type (with omitted `T?` fields defaulting to `null`).
- **`switch`.** A [`switch`](basics.md#switch) compares values using `===` semantics.
- **`Shared<T>` handles.** Two `Shared<T>` handles are equal when they point to the same shared cell.
- **Functions.** Functions cannot be compared with `===`.
- **`Map` and `Set`.** Keys and members match by value equality (`===`), so two distinct `{ x: 1, y: 2 }` objects represent the same key.

## Generics

Functions, classes, types, and interfaces can take type parameters, optionally constrained with `extends`:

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

- **Monomorphization.** `Stack<i32>` and `Stack<User>` compile to specialized machine code with exact inline layouts and no boxing.
- **Ownership in generics.** Inside generic code, a value of type `T` is treated as owned (moved or borrowed, never implicitly copied) unless constrained to a copied type. Ownership modes of generic functions are inferred per concrete instantiation.
- **Checked against constraints.** Generic bodies can only use operations promised by their `extends` constraint (`Equatable` for `===`, `Comparable` for `<`/`>`, or an interface/object type's fields and methods). Unconstrained `T` values can only be moved, borrowed, stored, and returned.
- **Type argument inference.** Calls (`identity(5)`) and constructors (`new Stack(items)`) infer type arguments from their arguments, defaulting whole-number literals to `number`. Write explicit type arguments (`make<string>()`, `new Stack<i32>()`) when inference has no argument to read from.

### Built-in interfaces

A type parameter may constrain `T` with one of the built-in interfaces:

```ts
function largest<T extends Comparable>(first: T, second: T): boolean {
  return first > second;
}

largest(3, 7);
largest(ann, ben);               // error: a `User` is no number and no string
new Map<() => void, number>();   // error: the key of a `Map` extends `Hashable`
```

| Interface     | Provides                      | Implemented by |
| ------------- | ----------------------------- | -------------- |
| `Copy`        | Copied on assignment          | Numbers, `boolean`, `string`, `null`, `Shared<T>`, `Weak<T>`, `Channel<T>`, `Handle<T>`, `StringPos`, `Pointer<T>` |
| `Clone`       | `.clone()`                    | Any type whose fields implement `Clone`, except disposable classes |
| `Equatable`   | `===` and `!==`               | Any type whose fields implement `Equatable` |
| `Comparable`  | `<`, `>`, `<=`, `>=`, `===`   | Numbers, `string`, and classes implementing it |
| `Hashable`    | `Map` / `Set` keys, `===`     | Any type whose fields implement `Hashable` |
| `Disposable`  | Deterministic cleanup         | Classes defining `[Symbol.dispose]()` |
| `Error`       | Standard error shape          | Classes with `message: string` |

### Supported generic features

Jolt supports generic functions, classes, type aliases, interfaces, `extends` constraints, default type arguments, and the built-in utility types `Partial`, `Pick`, `Omit`, and `Readonly`.
