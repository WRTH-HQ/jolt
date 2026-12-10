# Objects, interfaces, classes and generics

Status: object types, the objects written for them, their fields, `===` and
printing are checked and compiled. Everything from interfaces with methods on is a
design sketch. See [where the work stands](roadmap.md#where-the-work-stands).

## Objects

`type` and `interface` both declare an object type, as in TypeScript.

```ts
type Point = { x: number; y: number };

interface User {
  name: string;
  age: number;
  nickname: string?;
  readonly id: u64;
}

const p: Point = { x: 1, y: 2 };
const u: User = { name: "ada", age: 36, id: 1 };   // nickname is null
```

- **Fixed fields.** An object has exactly the fields its type lists. Every
  field must be given except `T?` fields, which default to `null`. Fields
  cannot be added or deleted later.
- **Fields are read and written with `.`**, as in `p.x`, `p.x = 3` and
  `p.x += 1`. A `readonly` field gets its value when the object is made and
  is never assigned after that.
- **An object written where a type is asked for is checked against that
  type**, field by field, so `{ x: 1 }` for a `{ x: i32 }` makes `x` an
  `i32`. Where no type is asked for, the object's type is made from its
  fields, and a whole-number literal in a field is a `number`. A field
  written as a name alone takes the value of that name: `{ x, y }` is
  `{ x: x, y: y }`.
- **A field whose type is `true` or `false` always holds that value.** It
  is a `boolean` that is given as that literal when the object is made and
  is never assigned. It is what [tells two objects of a union
  apart](types.md#union-types): `{ ok: true; ... } | { ok: false; ... }`.
  With `ok: boolean` in its place, the object is another type.
- **A field whose type is one whole number always holds that number.**
  `code: 200` is a `number` that is given as the literal `200` when the
  object is made and is never assigned. It tells the objects of a union
  apart as a string does. The number is a whole one from 0 to 4294967295.
- **Stored inline.** An object is its fields laid out side by side, with no
  hidden header and no heap allocation of its own. A `Point[]` of 1000
  elements is one block of 16,000 bytes.
- **Same shape, same type.** Two object types with the same field names and
  types are the same type, whatever they are called and whatever order the
  fields are written in. A `readonly` field and one that is not are
  different fields.
- **Nested objects** are stored inside their parent. A field that refers back
  to its own type must be a `Box`, which puts it on the heap:
  `next: Box<Node>?`. The compiler says so if it is missing.
- **Destructuring** a variable borrows its fields. Destructuring a call
  result that is owned gives owned names:
  `const [user, orders] = await Promise.all([...])` gives two owned values.
- **Spread** into a new object takes each field the way an assignment would:
  numbers and strings are copied, objects are moved. If anything was moved,
  the original is used up; spread a `.clone()` to keep it. A rest pattern
  (`const { id, ...rest } = user`) works the same way. See "moving out of
  what you own" in [ownership](ownership.md).
- **Field order in output.** `console.log` and JSON print fields in the
  order the type lists them. See [printing](#printing).

### Printing

`console.log` writes a value the way it is written in code, on one line.
The format is Jolt's own, and a version of Jolt does not change it.

```ts
type User = { name: string; age: number; nickname: string? };

const user: User = { name: "ada", age: 36 };
console.log(user);              // { name: "ada", age: 36, nickname: null }
console.log("user", user, 1);   // user { name: "ada", age: 36, nickname: null } 1
console.log([1, 2, 3], ["a"]);  // [1, 2, 3] ["a"]
```

- **A string printed on its own is its text.** Inside another value it is
  in `"`, with a `"` in it written `\"`, a `\` written `\\`, and a
  control character written as its escape: `\n`, `\t`, `\r`, and for any
  other its number in `\u{}`, as in `\u{1b}` and `\u{7}`. The number is in
  base 16 with small letters and no `0` in front. The control characters
  are those below `\u{20}` and from `\u{7f}` to `\u{9f}`. Every other
  character is written as it is.
- **An object is `{ name: value, ... }`**, and `{}` with no fields. A
  field's name is written as it is where it is made of the letters `a` to
  `z` and `A` to `Z`, digits and `_`, and does not start with a digit. Any
  other name is in `"`, written as a string is.
- **An object of a class has the name of its class in front**, as in
  `Point { x: 1, y: 2 }`. One with no fields is `Point {}`. Private fields
  are written like the others.
- **An array is `[a, b, c]`**, and `[]` with no elements. A
  [view](types.md#a-part-of-an-array-is-a-view) is written as an array
  of its elements.
- **A `Map` is `Map { "a" => 1, "b" => 2 }` and a `Set` is `Set { 1, 2 }`**,
  in the order they keep. With nothing in them they are `Map {}` and
  `Set {}`.
- **A `Result` is `Ok(value)` or `Err(error)`**, and `Ok()` where it holds
  no value.
- **Other values** are written as `console.log` writes them on their own. A
  `T?` that holds nothing is `null`, and a value of a union is written as
  the type it holds.
- **All of a value is written, on the one line.** No line is broken
  however long it gets, nothing is left out however deep an object goes or
  however many elements an array has, and nothing is lined up in columns.
- **An object is printed as it is once every argument is worked out.** In
  `console.log(user, rename(user))` the call changes `user` before the line
  is written, so the line shows the new name.
- **Fields are in the order the type lists them.** Where the same fields
  are listed in more than one order, the first type in the file that lists
  them decides. Where no type lists them, the first object written with
  them does.

### Passing an object with extra fields

A parameter typed with a smaller shape accepts any object that has at least
those fields. The compiler builds a version of the function for each concrete
type it is called with, so there is no run-time cost.

```ts
function label(x: { name: string }): string {
  return x.name.toUpperCase();
}

label(u);                                   // ok: User has `name`
const small: { name: string } = u;          // error: would drop fields
const fixed: { name: string } = { name: u.name };   // ok
```

- The field types must match exactly. A `{ kind: string }` parameter does
  not accept an object whose `kind` is `"circle" | "square"`, and a
  `{ nick: string? }` parameter does not accept one whose `nick` is a
  `string`. TypeScript accepts both and lets the function write a value the
  caller's type does not allow.
- Only public fields count.
- The function may read or change the object. It may not keep it: storing
  or returning it needs the exact type.

## Interfaces with methods

An interface describes what a value can do. Any class with the right methods
satisfies it. Writing `implements` is optional and checked, as in TypeScript.

"The right methods" includes how they treat their arguments. An interface
method says whether it changes `this` (`mut this`), keeps an argument
(`own`) or returns a borrow (`ref`); see [ownership](ownership.md). A class
method fits only if it does no more than that: a method that changes `this`
does not fit an interface method that only reads, and one that returns a
borrow does not fit one that returns an owned value.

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

describe(new Circle(2));     // compiled for Circle: direct call, no allocation
describe(new Square(3));     // compiled for Square
```

To store a mix of classes behind one interface, put them in a `Box`. Each
value then lives on the heap with a method table, and calls go through the
table:

```ts
const shapes: Box<Shape>[] = [new Circle(1), new Square(2)];
for (const s of shapes) console.log(s.area());
```

- **As a parameter type**: free. One compiled version per concrete class.
  Each version is checked as a function of its own, so what it does to the
  object it is passed is what that class does. A class is passed where an
  interface is asked for when it has every field and method the interface
  names, with the same types; `implements` need not be written. An object
  written as `{ ... }` is never one.
- **In a `Box`**: one heap allocation per value and an indirect call per
  method. Writing `Shape[]` for a mixed list is an error that suggests
  `Box<Shape>[]`, so the allocation is always visible in the type.
- **For a fixed set of cases**, a union (`Circle | Square`) is cheaper and
  lets `switch` check that every case is handled.

- **`this` is written first among the parameters of a method to say what
  the method does to its object**: `scale(mut this, by: number)` changes
  it, and `close(own this)` takes it over. With neither, an interface
  method only reads its object. A class method may write the same, as a
  promise its body is checked against; without it, what the method does is
  worked out from its body.
- **`implements` is checked.** The class has every field and method the
  interface asks for, none of them private, with the same types. A method
  declared in an interface with no result type returns nothing.

Interfaces may extend other interfaces: `interface Solid extends Shape` has
the fields and methods of `Shape` and then its own. A class that has all of
them fits `Solid`, and fits `Shape` as well.

## Classes

Classes keep their TypeScript form: fields, constructors, parameter
properties, methods, getters and setters, `static`, `private`, `readonly`,
`implements`.

- **A class is its own type.** Two classes with the same fields are
  different types, and a class instance is not interchangeable with a plain
  object of the same shape. It can still be passed to a function that reads
  some of its fields, as above.
- **A constructor sets every field before it uses `this`.** Until each field
  has a value, the constructor may assign fields and nothing else: no
  reading `this`, no method calls on it, no passing it on. A field written
  with a value, as in `count = 0`, has it before the constructor starts,
  and a `T?` field written with none holds `null`. A class with no
  constructor is made by `new Name()`, and every field of it has a value
  that way. A `readonly` field is given its value by the constructor or
  where it is declared, and nowhere else.
- **A constructor parameter written with `public`, `private` or `readonly`
  is a field.** The argument is in the field before the first line of the
  constructor, so the constructor reads it as `this.name`, and the bare
  name there is an error. These fields come before the ones the class body
  lists.
- **`private` is checked.** A private field or method is used by the
  methods of its class, and by the functions written inside them.
- **A getter runs where its name is read, and a setter where the name is
  given a value.** `counter.value = 3` is a call of the setter and gives no
  value itself. A name with a getter and no setter cannot be given a
  value.
- **A method is called on an object, and `this` is that object.** Whether
  the method reads it, changes it or keeps a part of it is worked out as
  for a parameter ([ownership](ownership.md), rule 2).
- **`static` fields are constants.** A static field follows the rule for a
  module-level `const`: its value is known at compile time and it is
  read-only all the way down. Static methods are unrestricted. A counter
  shared by every instance goes in a `Shared` that is passed in.

```ts
class Counter {
  private count = 0;

  get value(): number { return this.count; }
  bump(): void { this.count += 1; }           // changes `this`: inferred `mut this`
}

const c = new Counter();
c.bump();
```

- **`new` does not allocate.** The instance lives wherever its owner puts it:
  in a local, inside another object, or in an array element.
- **No `extends` between classes.** Share behaviour with interfaces and by
  holding one object inside another. This follows Rust; it keeps layout and
  ownership simple.
- **Cleanup.** A class with a `[Symbol.dispose]()` method has it called
  automatically when its owner's scope ends, on every exit path. There is no
  `using` keyword because every binding behaves that way.

```ts
class TempFile {
  constructor(public path: string) {}
  [Symbol.dispose](): void { fs.remove(this.path) catch {}; }
}

function work(): void {
  const tmp = new TempFile("/tmp/scratch");
  fill(tmp.path);
}                          // tmp disposed here, on every exit path
```

Where a cleanup runs:

- **At the end of the block that declares the variable**, and on every other
  way out of it: `return`, `break`, `continue`, and the early return that
  `try` makes. Variables are cleaned up last declared first.
- **An object with no name is cleaned up once the statement that made it has
  used it.** `send(new TempFile(path))` cleans up after `send` returns, and
  `console.log` cleans up after the line is printed.
- **A variable that is given a new object has its old one cleaned up**, once
  the new one is made. That goes for `null` given to a `T?` as well.
- **An object that is returned is not cleaned up.** `return tmp` and
  `return Ok(tmp)` hand it to the caller, whose variable cleans it up.
- **An object that moves is cleaned up by its new owner.** Stored in a
  field, given to another variable or passed to a function that keeps it,
  it is no longer the first variable's to clean up. Where it moves on one
  path only, it is cleaned up once on either.
- **An object in a field is cleaned up with the object that holds it**,
  after that object's own cleanup, in the order the fields are declared.
- **Not when the program stops.** `panic`, a bug and `exit` end the
  program without running cleanups.

Three rules make cleanup run exactly once:

- **Only the compiler calls it.** `tmp[Symbol.dispose]()` in your own code is
  a compile error. To clean up early, end the scope or pass the value to a
  function that takes it.
- **It may change `this` but not give it away.** Moving `this`, or a field
  out of `this`, inside the method is a compile error. After the method
  returns, the fields are cleaned up in turn.
- **It cannot fail.** It takes nothing and returns `void`, so a `Result`
  inside it has to be handled there, as `catch {}` does above.

A class with cleanup stands for one real thing, such as one open file, so
it cannot be duplicated or taken apart:

- **No automatic `.clone()`.** It has one only if the class defines it.
- **Its fields cannot be moved out and it cannot be spread.** Otherwise
  cleanup would run on an object with a piece missing.

## Equality

`===` and `!==` compare contents. `==` and `!=` are removed; the compiler
offers to rewrite them.

```ts
const a: Point = { x: 1, y: 2 };
const b: Point = { x: 1, y: 2 };
a === b;                   // true: same contents
```

- **Objects** are equal when every field is equal. **Arrays** are equal when
  they have the same length and equal elements, at any depth: an array of
  arrays and an object that holds an array are compared the same way. A
  [view](types.md#a-part-of-an-array-is-a-view) is compared with a view
  as the elements it has.
- **An array written after `===` or `!==` is an array of the type of the
  value before it**, so `names === []` asks whether `names` has no
  elements, whatever it holds.
- **An object written after `===` or `!==` that has the fields of the value
  before it is checked against that value's type**, as one written where a
  type is asked for is. So `p === { x: 1, y: 2 }` compares two `Point`
  objects, whatever the types of the fields of a `Point` are. A `T?` field
  may be left out of it, as of any object written, and is `null`. One with
  other fields is an object of another type, and the comparison is rejected.
- **A [`switch`](basics.md#switch) on an object compares it with each `case`
  the same way.** An object written as a `case` is an object of the type
  that is switched on, so it gives every field of that type.
- **`Shared<T>` handles** are equal when they refer to the same object, which
  is the TypeScript meaning.
- **Functions** cannot be compared.
- **`Map` keys and `Set` members** are matched the same way, by contents. Two
  separate `{ x: 1, y: 2 }` objects are one key. In TypeScript they are two.

## Generics

Generics use TypeScript syntax. `extends` names an interface the type must
satisfy.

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

const s = new Stack<i32>();    // stores raw i32 values, no boxing
```

- **Compiled per type.** `Stack<i32>` and `Stack<User>` are separate compiled
  code, each with the exact layout of its element.
- **A `T` is borrowed or moved, never copied**, inside generic code, because
  it might be an object. Declare `T extends Copy` when the code needs to copy
  values freely.
- **Whether an argument is read, changed or kept is worked out per compiled
  type**, like everything else about generic code.
- **You can only use what the constraint promises.** `item === target` needs
  `T extends Equatable`; `a < b` needs `T extends Comparable`. With no
  constraint, a value of type `T` can be passed on, kept and returned, and
  nothing else: `value.name` and `a + b` are compile errors in the function
  itself, whatever it is called with.
- **`extends` names an interface or an object type.** Inside the function a
  value of type `T` then has the fields and the methods that type names, and
  a call uses `T` only with a type that has them all. A result of type `T`
  is of the type the call passed, so what `larger(a, b)` returns has every
  field of the class of `a`.
- **`new` says what the type parameters of a class are** the way a call
  does: with what the constructor is passed, as in `new Box(5)`, or with
  types written after the name, as in `new Box<number>(5)`. Where a type
  is written, the class is written with its types: `Box<number>`.
- **A call says what each type parameter is.** It is the type of an
  argument passed where the parameter has that type, as in `identity(5)`,
  or what a function that is passed returns, as in
  `apply(4, (n: number) => n * 2)`. A whole-number literal makes it a
  `number`. Where no argument says it, it is written after the name:
  `make<string>()`.

### Built-in interfaces

A type parameter that extends one of these promises what its type can do,
and the function or the class is used only with types that can. Without
the promise, `a === b`, `a < b` and `a.clone()` on values of a type
parameter are compile errors in the code itself, with the interface to
write as the help. A `Comparable` or a `Hashable` type is compared with
`===` as well. A type parameter extends one interface. `Copy` is not
built yet: a value of a type parameter is moved or borrowed.

```ts
function largest<T extends Comparable>(first: T, second: T): boolean {
  return first > second;
}

largest(3, 7);              // fine: numbers are put in order
largest(ann, ben);          // error: a `User` is no number and no string
new Map<() => void, number>();   // error: the key of a `Map` extends `Hashable`
```

| Interface     | Gives                         | Who has it                               |
| ------------- | ----------------------------- | ---------------------------------------- |
| `Copy`        | Copied on assignment          | Numbers, `boolean`, `string`, `null`, and the handle types `Shared<T>`, `Weak<T>`, `Channel<T>`, `Handle<T>`, `StringPos`, `Ptr<T>` |
| `Clone`       | `.clone()`                    | Any type whose fields all have it, except classes with cleanup |
| `Equatable`   | `===`                         | Any type whose fields all have it        |
| `Comparable`  | `<`, `>`, sorting             | Numbers, `string`; classes that define it |
| `Hashable`    | Use as a `Map` or `Set` key   | Any type whose fields all have it        |
| `Disposable`  | Automatic cleanup             | Classes with `[Symbol.dispose]()`        |
| `Error`       | The usual shape for an error  | Classes with `message: string`           |

### Type-level features

- **Supported**: generic functions, classes, types and interfaces; `extends`
  constraints; default type arguments; `Partial`, `Pick`, `Omit`, `Readonly`.
- **Not supported for now**: conditional types, mapped types, template
  literal types, `keyof` arithmetic.

## Open questions

- **Class inheritance.** Whether single `extends` is worth adding later for
  familiarity.
- **Compile time.** One compiled copy per type is fast to run and slow to
  build. Types with the same layout should share code where possible.
