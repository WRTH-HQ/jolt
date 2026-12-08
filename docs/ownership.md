# Ownership in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt has no garbage collector. Every object has one owner, and everything
else that touches it holds a **borrow**: a pointer to the object where it
already lives, which costs nothing to create. This is the model Rust uses,
and it is where Rust's speed comes from.

Jolt differs from Rust in two ways:

- **Nothing is written down.** The compiler works out what is a borrow and
  what is a move by reading the code, so Jolt reads as plain TypeScript.
- **A borrow cannot be stored inside an object.** That is the one case that
  needs Rust's lifetime annotations, so Jolt has none.

## Where a borrow can live

| Place                                   | Borrow allowed? |
| --------------------------------------- | --------------- |
| Function parameter                      | Yes             |
| Local variable                          | Yes             |
| Loop variable                           | Yes             |
| Result of a function or method          | Yes             |
| Closure held in a local or passed as an argument | Yes    |
| Field of an object or class             | No: fields own their values |
| Element of an array, `Map` or `Set`     | No: collections own their values |
| Closure that is returned or stored in a field | No: it owns what it uses |
| Task that is not awaited where it is created  | No: it owns what it uses |

## Rule 1: every object has one owner

An object is created with one owner. Giving it a second name does not copy
it and does not create a second owner.

```ts
type User = { name: string; age: number };

const a: User = { name: "ada", age: 36 };
const b = a;              // `b` is another name for the same object
b.age += 1;
console.log(a.age);       // 37, as in TypeScript

const n = a.age;          // numbers are copied
const s = a.name;         // strings are copied
const c = a.clone();      // a separate object
```

- **Copied**: `number`, sized numbers, `boolean`, `string`, `null`,
  `Shared<T>` handles.
- **Borrowed or moved**: objects, arrays, `Map`, `Set`, class instances,
  closures. Rule 2 says which.
- **`const` and `let`** mean what they mean in TypeScript. `const` stops the
  name from being reassigned; it does not freeze the object's fields.
- **A `const` at module level is the exception**: it is read-only all the
  way down. Nothing may change it or move it, so every task can read it
  safely. There is no global mutable state; see [projects](projects.md).

## Rule 2: the compiler works out how each name uses its object

This applies the same way to parameters and to local variables.

| What the code does through the name | It is            | Effect on the original                |
| ----------------------------------- | ---------------- | ------------------------------------- |
| Only reads                          | a read borrow    | Still usable                          |
| Changes it                          | a `mut` borrow   | Still usable, and it sees the changes |
| Stores it or otherwise keeps it     | a move (`own`)   | No longer usable                      |

**Parameters:**

```ts
function greet(user: User): string {
  return `hello ${user.name}`;         // reads
}

function birthday(user: User): void {
  user.age += 1;                       // changes
}

function archive(store: User[], user: User): void {
  store.push(user);                    // keeps `user`, changes `store`
}

const u: User = { name: "ada", age: 36 };
greet(u);            // lent, read-only
birthday(u);         // lent, changed in place
archive(store, u);   // moved in
greet(u);            // error: `u` was moved into `archive`,
                     //        which stores it in `store` (line 10)
                     // help: pass `u.clone()` to keep your copy
```

**Local variables:**

```ts
const first = users[0];           // a borrow of the element: no copy
console.log(first.name);

const cfg = app.config;           // a borrow of the field
cfg.retries += 1;                 // changes app.config in place

const kept = users[0];
archive(store, kept);             // error: `users[0]` is inside `users` and
                                  //        cannot be moved out
                                  // help: `users[0].clone()` or `users.remove(0)`
```

All of this is valid TypeScript, and when it compiles it behaves the way
TypeScript does: every name for an object sees the same object.

### `mut` and `own`

The modes have names, `mut` and `own`, for the places where there is no code
for the compiler to read. An unmarked parameter there is a read borrow.

```ts
interface Sink {
  write(mut this, own chunk: Bytes): void;     // an interface method
}

class Button {
  onClick: (mut event: ClickEvent) => void;    // a function stored in a field
}

@extern("C")
declare function free(own p: Ptr<u8>): void;   // a C function
```

Everywhere else they are inferred, and you do not write them:

- **Functions and methods**, including the mode of `this`.
- **Local variables.**
- **Callbacks passed as arguments.** The callback's modes come from the
  closure you pass, so one `forEach` serves closures that read, change or
  keep each element.

```ts
users.forEach((u) => console.log(u.name));     // reads each user
users.forEach((u) => { u.age += 1; });         // changes each user in place
```

The editor shows the inferred mode on hover and as an inline hint at calls
that move a value. You may still write `mut` or `own` on any parameter; the
compiler then checks the body against it. Library authors do this on the
functions whose behaviour they want to promise.

Why these words and not others is recorded in [decisions](decisions.md).

## Rule 3: functions can return a borrow

A function that returns one of its parameters, or part of one, returns a
borrow. Nothing is copied.

```ts
class Registry {
  private users: Map<u64, User> = new Map();

  get(id: u64): User? {
    return this.users.get(id);        // a borrow of the stored User
  }
}

const u = registry.get(42);           // no copy
console.log(u?.name);
if (u !== null) u.age += 1;           // changes the User inside the registry

function older(a: User, b: User): User {
  return a.age > b.age ? a : b;       // a borrow of whichever is older
}
```

- **The result borrows from the arguments it came from.** `u` borrows from
  `registry`; the result of `older(x, y)` borrows from both `x` and `y`.
- **Changing through the result needs the right to change the source.**
  `u.age += 1` is allowed because `registry` may be changed here.
- **To hand over ownership instead**, mark the parameter `own`, or return a
  new object.
- **In a signature with no body**, a borrowed result is written `ref`:
  `get(id: u64): ref User?`. An unmarked result is owned. A `ref` result is
  assumed to borrow from every parameter that is not `own`, so all of them
  are protected while it is in use.
- **A result is borrowed on every path or owned on every path.** Mixing the
  two is a compile error that suggests `.clone()`:

```ts
function getOrGuest(reg: Registry, id: u64): User {
  return reg.get(id) ?? { name: "guest", age: 0 };
  // error: one path returns a borrow of `reg`, the other a new object
  // help: `reg.get(id)?.clone() ?? { name: "guest", age: 0 }`
}
```

- **An `async` function always returns an owned value.** Its result is
  delivered after the call has ended, so it cannot point into an argument.
- **A temporary lives as long as the local that borrows from it.** In
  `const first = loadUsers()[0]`, the array returned by `loadUsers()` is
  kept until `first` is last used.

## Rule 4: a borrow never goes into a field or a collection

Fields and collection elements always own their values. Putting a borrowed
object into one is therefore a move, and it is an error if the object cannot
be moved.

```ts
type Cache = { latest: User };

function remember(cache: Cache, user: User): void {
  cache.latest = user;        // keeps `user`: the parameter is `own`
}

const u = registry.get(42);
cache.latest = u;             // error: `u` is borrowed from `registry`
                              // help: `u.clone()`
```

This is the rule that removes lifetime annotations. A borrow only ever lives
in a parameter, a local or a result, all inside one function body, so the
compiler can always see where it starts and where it is last used.

## Rule 5: while a borrow is in use, its source is protected

A borrow lasts from where it is created to where it is last used. During
that time:

- **A read borrow** freezes its source. The source can be read, but not
  changed, moved or freed.
- **A `mut` borrow** is exclusive. The source cannot be used at all.

```ts
const first = users[0];
users.push(newUser);              // error: `users` is borrowed by `first`,
console.log(first.name);          //        which is used on the next line

const first = users[0];
console.log(first.name);          // last use of `first`
users.push(newUser);              // ok: the borrow is over
```

The `push` in the first version could move the array's storage and leave
`first` pointing at freed memory. This is the bug the rule exists to stop.

**Narrowing ends when the value might have changed.** After
`if (typeof s.v === "string")` or `if (s.nick !== null)`, the compiler
treats the value as checked only until the next change to it, or to anything
that contains it. Passing it to a function that changes it counts.

```ts
if (s.nick !== null) {
  rename(s);                    // `rename` changes `s`
  s.nick.trim();                // error: `s.nick` may be null again; check it again
}
```

TypeScript keeps the narrowing here. Jolt cannot, because a stale check
would read memory as the wrong type.

The same rule covers the arguments of a call:

```ts
function transfer(from: Account, to: Account, amount: number): void {
  from.balance -= amount;
  to.balance += amount;
}

transfer(a, b, 50);                        // ok: different objects
transfer(a, a, 50);                        // error: `transfer` changes both
                                           //        parameters, so they must differ
merge(bank.checking, bank.savings);        // ok: separate fields
audit(bank, bank.savings);                 // error: `bank.savings` is inside `bank`,
                                           //        which `audit` changes
transfer(accts[i], accts[j], 50);          // error: cannot prove i !== j
```

For the last case the standard library provides `accts.swap(i, j)` and
`accts.pair(i, j, (x, y) => ...)`, which check `i !== j` at run time.

## Rule 6: loops and closures

### Loops

A `for...of` loop borrows the collection for the whole loop. The loop
variable borrows each element.

```ts
for (const u of users) {
  console.log(u.name);
  users.push(u.clone());        // error: `users` is borrowed by the loop
}

for (const u of users) u.age += 1;          // changes each element in place
for (const [id, user] of registry) { ... }  // destructured names borrow too
```

A loop that keeps its elements takes the whole collection, so it is allowed
only on a collection the code owns. Elements the body does not keep are
freed when the loop ends.

```ts
for (const u of users) archive(store, u);   // ok if `users` is ours: it is consumed
for (const u of this.users) archive(store, u);
// error: `this.users` is borrowed and cannot be emptied this way
// help: `this.users.drain()` takes the elements and leaves an empty array
```

`map.keys()`, `map.values()`, `array.entries()` and the like can be used
directly in a `for...of` or a method chain. They cannot be stored in a
variable, because they would be objects holding a borrow.

### Closures

A closure borrows what it uses for as long as the closure itself is only a
local or an argument. A closure that is kept (returned, stored in a field,
handed to something that stores it) owns what it uses instead.

```ts
const user = loadUser();
const greet = () => console.log(user.name);    // borrows `user`
greet();
console.log(user.age);                         // fine

let total = 0;
orders.forEach((o) => { total += o.amount; }); // borrows `total` for the call
console.log(total);

orders.forEach((o) => { orders.push(o.clone()); });
// error: `orders` is borrowed by `forEach` and also changed by the callback

function counter(): () => number {
  let n = 0;
  return () => { n += 1; return n; };    // kept, so `n` lives in the closure
}
```

Three further rules keep closures safe.

**A borrow handed to a callback stays inside the callback.** The callback
may not return it or assign it to a variable declared outside. Otherwise it
would outlive the call that lent it.

```ts
let oldest: User? = null;
users.forEach((u) => { if (oldest === null || u.age > oldest.age) oldest = u; });
// error: `u` is borrowed for this call only and cannot be stored in `oldest`
// help: use a `for...of` loop, where the borrow lasts as long as `users` is unchanged
```

**A kept closure takes its variables with it, numbers and strings
included.** In TypeScript the closure and the code outside share the
variable. In Jolt they cannot, so using it outside afterwards is an error
whenever either side changes it.

```ts
let clicks = 0;
button.onClick = () => { clicks += 1; };   // kept: `clicks` now belongs to the closure
console.log(clicks);                       // error: `clicks` was taken by the closure
                                           // help: use `new Shared(0)` to share a counter
```

**Calling a stored function counts as changing it.** A kept closure may
carry state, and its type does not say whether calling it alters that state.
So a method that calls `this.onClick(e)` changes `this`, and two tasks may
not call the same stored function at once. A closure passed straight to a
function as an argument is not affected: there the compiler sees its body.

## Rule 7: memory is freed when the owner's scope ends

Destruction is deterministic and runs in reverse declaration order. A moved
object is freed by its new owner, never twice. An owner cannot be freed while
a borrow of it is still in use (rule 5).

```ts
function save(path: string, data: Bytes): Result<void, IoError> {
  const f = try File.create(path);    // `f` owns the handle
  try f.write(data);
  return Ok();
}                                     // `f` freed on every path: file closed
```

## Rule 8: shared ownership is opt-in

Trees with parent links, graphs, and caches shared between owners do not fit
single ownership. They use library types, so the cost is visible in the type:

- `Shared<T>`: one object with many handles that can be stored anywhere.
  Reads and changes go through `read` and `update`. See
  [concurrency](concurrency.md).
- `Weak<T>`: a handle that does not keep the object alive, for back links.
- `Pool<T>` and `Handle<T>`: the cheap way to build trees with parent links
  and graphs. A pool owns the objects; a handle is a small copyable value
  that can be stored anywhere.

```ts
type Node = { name: string; parent: Handle<Node>?; children: Handle<Node>[] };

const nodes = new Pool<Node>();
const root = nodes.add({ name: "root", children: [] });
const leaf = nodes.add({ name: "leaf", parent: root, children: [] });
nodes.get(root)!.children.push(leaf);

nodes.remove(leaf);
nodes.get(leaf);            // null: the handle is out of date, never dangling
```

A handle carries a slot number and a generation count. `get` checks both, so
a handle to a removed object gives `null` even after the slot is reused.
This is the technique used by game engines and by the Vale language. It
costs one comparison per lookup, with no reference counting and no lock.

## A complete example

This is valid TypeScript apart from `Item?`, which TypeScript spells
`Item | null`.

```ts
type Item = { sku: string; qty: number };
type Inventory = { items: Item[] };

function find(inv: Inventory, sku: string): Item? {
  for (const item of inv.items) {
    if (item.sku === sku) return item;     // a borrow of the element
  }
  return null;
}

function receive(inv: Inventory, item: Item): void {
  const existing = find(inv, item.sku);    // borrows from `inv`, no copy
  if (existing !== null) {
    existing.qty += item.qty;              // changes the element in place
  } else {
    inv.items.push(item);                  // keeps `item`
  }
}

function total(inv: Inventory): number {
  let sum = 0;
  for (const item of inv.items) sum += item.qty;
  return sum;
}

function main(): void {
  const inv: Inventory = { items: [] };
  const bolt: Item = { sku: "bolt-m4", qty: 100 };

  receive(inv, bolt);                          // `bolt` moved in
  receive(inv, { sku: "bolt-m4", qty: 50 });
  console.log(total(inv));                     // 150
  // console.log(bolt.qty);   // error: `bolt` was moved into `receive`
}                                              // `inv` freed: all memory released
```

The compiler infers:

- `find(inv, sku)`: both read; the result borrows from `inv`.
- `receive(mut inv, own item)`: `inv` is changed, `item` is kept.
- `total(inv)`: read.

Nothing in this program is copied except numbers and strings.

## What the checker has to do

1. **Mode inference.** For each parameter and local, find its strongest use:
   read, then `mut`, then `own`. Calls to other functions use their modes;
   recursive groups are solved by repeating until nothing changes.
2. **Move tracking.** For each owner, track whether it is usable or moved at
   each point. An object moved on one branch of an `if` is unusable after it.
3. **Borrow tracking.** For each borrow, record what it borrows from and
   where it is last used. Reject any use of the source in between that rule 5
   forbids. A call's result borrows from the arguments the callee says it
   may come from.
4. **Keep check.** A borrow never flows into a field, a collection, or a
   closure or task that is kept.

Every step looks at one function body at a time. There are no lifetime
parameters and nothing to annotate, because rule 4 keeps borrows out of
types.

## What this design gives up compared to Rust

- **No borrows in fields.** A struct cannot hold a view into someone else's
  data, so there are no borrowing iterator objects and no parser that points
  into its input. These use `Shared<T>`, indices, or own their data.
- **Modes are not visible in the code.** `process(order)` may read, change or
  consume `order`; the editor shows which.
- **Changing a function's body can change what callers may do**, because
  modes are inferred. The result is always a compile error at the caller,
  never a silent change. Writing the mode on a function pins it.

## Open questions

- **Borrows inside other values.** A borrowed result may be optional
  (`User?`). Whether it may also sit in a tuple or a `Result`.
- **Partial borrows across calls.** Whether calling a method that touches
  one field should leave the object's other fields free to use.
