# Ownership in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt has no garbage collector. Every object has one owner, and functions
borrow their arguments for the length of the call. The compiler works out
how each function uses its parameters by reading the function body, so most
Jolt code carries no ownership annotations and reads as plain TypeScript.

A borrow exists only while a call is running and can never be stored. That is
why Jolt has no reference types and no lifetime annotations.

## Rule 1: every object has one owner

Assigning or returning an object, or handing it to something that keeps it,
*moves* it. The old name becomes unusable.

```ts
type User = { name: string; age: number };

const a: User = { name: "ada", age: 36 };
const b = a;              // move: `a` is gone
console.log(a.name);      // error: `a` was moved to `b` on line 4
                          // help: write `a.clone()` to keep both
const n = b.age;          // fine: numbers are copied
const s = b.name;         // fine: strings are copied
```

- **Copied**: `number`, sized numbers, `boolean`, `string`, `null`,
  `Shared<T>` handles. The source stays usable.
- **Moved**: objects, arrays, `Map`, `Set`, class instances, closures.
- **Fields**: taking a moved-type field out of an object you own
  (`const xs = inv.items`) consumes the whole object. Taking one out of a
  borrowed object is an error. Clone the field to keep the object.
- **`const` and `let`** mean what they mean in TypeScript. `const` stops the
  name from being reassigned; it does not freeze the object's fields.
  `readonly` fields work as in TypeScript.

This is the one place where Jolt behaves differently from TypeScript on
ordinary code. In TypeScript `a` and `b` would both point at the same object.

## Rule 2: functions borrow, and the compiler works out how

You write parameters exactly as in TypeScript. The compiler reads the body
and picks one of three modes for each parameter:

| What the body does with the parameter         | Mode    | Effect on the caller              |
| --------------------------------------------- | ------- | --------------------------------- |
| Only reads it                                 | read    | Keeps the value, unchanged        |
| Changes it                                    | `mut`   | Keeps the value, possibly changed |
| Stores it, returns it, or otherwise keeps it  | `own`   | Loses the value: it is moved in   |

```ts
function greet(user: User): string {
  return `hello ${user.name}`;         // reads: read borrow
}

function birthday(user: User): void {
  user.age += 1;                       // changes: mut borrow
}

function archive(user: User): void {
  store.push(user);                    // keeps: takes ownership
}

const u: User = { name: "ada", age: 36 };
greet(u);            // lent, read-only
birthday(u);         // lent, changed in place
archive(u);          // moved in
greet(u);            // error: `u` was moved into `archive`,
                     //        which stores it in `store` (line 10)
                     // help: pass `u.clone()` to keep your copy
```

All three functions are valid TypeScript as written.

- **Seeing the mode.** The editor shows the inferred mode on hover, and the
  compiler writes it into generated declaration files, the same way
  TypeScript handles inferred return types.
- **Writing the mode.** You may write `mut` or `own` on a parameter to state
  the mode yourself. The compiler then checks the body against it.

```ts
function archive(own user: User): void { ... }
function birthday(mut user: User): void { ... }
```

- **Where you must write it.** Signatures with no body have nothing to infer
  from: interface methods and function types. There an unmarked parameter is
  a read borrow, and `mut` or `own` must be written when needed.

```ts
interface Sink {
  write(mut this, own chunk: Bytes): void;
}
type Visitor = (mut node: Node) => void;
```

- **Methods.** The mode of `this` is inferred the same way. A method that
  changes a field borrows `this` mutably.

The cost of inferring modes is that changing a function's body can change
what its callers are allowed to do. Writing the mode on exported functions
pins it down.

## Rule 3: a borrow is never stored

A borrowed parameter cannot end up in a field, a collection, a return value,
or a closure that outlives the call. If the body does any of those, the
parameter is `own` by rule 2, and the caller gives the value up.

```ts
type Cache = { latest: User };

function remember(cache: Cache, user: User): void {
  cache.latest = user;        // stores `user`: inferred `own user`
}

function older(a: User, b: User): User {
  return a.age > b.age ? a : b;     // returns them: both inferred `own`
}

const winner = older(x, y);   // `x` and `y` are both moved in
console.log(x.name);          // error: `x` was moved into `older`
```

Fields always hold owned values and return values are always owned. A borrow
never outlives the call that created it, so the compiler never has to work
out how long one lives.

## Rule 4: a changing borrow is exclusive

Within one call, an argument the function changes must not overlap any other
argument.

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
transfer(accts[i], accts[j], 50);          // error: cannot prove i != j
```

For the last case the standard library provides safe helpers such as
`accts.swap(i, j)` and `accts.pair(i, j, (x, y) => ...)`, which check
`i != j` at run time.

Because of rule 3, the arguments of a single call are the only place two
names can reach the same memory. The check is therefore local to each call.

## Rule 5: loops and closures borrow for their scope

A `for...of` loop lends the collection for the whole loop. The loop variable
borrows each element, in the mode the body needs.

```ts
const users: User[] = loadUsers();

for (const u of users) {
  console.log(u.name);          // reads each element
  users.push(u.clone());        // error: `users` is lent to the loop
}

for (const u of users) u.age += 1;      // changes each element in place
for (const u of users) archive(u);      // moves each element: consumes `users`
```

Closures follow from where they appear:

- **A closure written directly as an argument** runs during the call, so it
  borrows what it uses. Its captures count as extra arguments for rule 4.
- **A closure anywhere else** (stored in a variable, returned, kept by the
  function it is passed to) might outlive the scope, so the objects it uses
  are moved into it.

```ts
let total = 0;
orders.forEach((o) => { total += o.amount; });   // borrows `total` for the call
console.log(total);                              // borrow is over

orders.forEach((o) => { orders.push(o.clone()); });
// error: `orders` is lent to `forEach` and also changed by the callback

function counter(): () => number {
  let n = 0;
  return () => { n += 1; return n; };    // escapes, so `n` lives in the closure
}
```

## Rule 6: reaching inside a container

Nothing can return a borrow, so a `get` method cannot hand out a reference to
an element. The options, cheapest first:

1. **Use the element in place.** `greet(users[0])` lends it for the call.
   `users[0].age += 1` changes it in place.
2. **Numbers and strings come out by copy.** `const name = users[0].name`.
3. **Scoped access through a callback.**
   `cache.with(key, (v) => render(v))` lends `v` to the callback.
4. **Return an index or key** instead of the element, then use option 1.
5. **Clone** when you need your own object.

## Rule 7: memory is freed when the owner's scope ends

Destruction is deterministic and runs in reverse declaration order. A moved
object is freed by its new owner, never twice.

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

- `Shared<T>`: one object with many handles, as in TypeScript. Handles copy
  like strings; reads and changes go through `read` and `update`. See
  [shared state](concurrency.md).
- `Weak<T>`: a handle that does not keep the object alive, for back links.
- Indices into an array: the cheapest way to build graphs.

## A complete example

Apart from the return type `usize?`, this is valid TypeScript.

```ts
type Item = { sku: string; qty: number };
type Inventory = { items: Item[] };

// Returns an index, not a reference (rule 6, option 4).
function find(inv: Inventory, sku: string): usize? {
  for (let i = 0; i < inv.items.length; i++) {
    if (inv.items[i].sku === sku) return i;
  }
  return null;
}

function receive(inv: Inventory, item: Item): void {
  const i = find(inv, item.sku);
  if (i === null) {
    inv.items.push(item);            // keeps `item`
  } else {
    inv.items[i].qty += item.qty;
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

- `find(inv, sku)`: both read.
- `receive(mut inv, own item)`: `inv` is changed, `item` is kept.
- `total(inv)`: read.

## What the checker has to do

1. **Mode inference.** For each function, find the strongest use of each
   parameter: read, then `mut`, then `own`. Calls to other functions use
   their modes; recursive groups are solved by repeating until nothing
   changes.
2. **Move tracking.** For each local, track whether it is usable or moved at
   each point. An object moved on one branch of an `if` is unusable after it.
3. **Overlap checking.** For each call, compare the argument paths and
   closure captures. A `mut` path must not be equal to, or contain, any other
   path in the same call.
4. **Loop freezing.** A collection is lent for the body of its `for...of`.

There is no lifetime inference and no region solving.

## What this design gives up

- **No stored views.** There is no array slice type that can live in a
  variable or field.
- **No external iterators that borrow.** Iteration is `for...of` and callback
  methods (`forEach`, `map`, `filter`), which the compiler can inline.
- **More clones than Rust** when a function wants to return part of its
  input.
- **Modes are not visible at the call site.** `process(order)` may read,
  change, or consume `order`; the editor shows which.

## Open questions

- **Projections.** Hylo solves the "return part of the input" problem with
  accessors that yield a borrow for a scope. This would remove most of the
  clones above and is the most valuable later addition.
- **Local aliases.** Whether `const u = users[0]` can be a scoped borrow
  rather than an error.
- **Closures stored in locals.** These currently take their captures, which
  is stricter than necessary when the closure never leaves the scope.
- **Pinning exported modes.** Whether a compiler flag should require written
  modes on exported functions.
- **Global state.** Mutable globals break the per-call overlap check, so they
  need to be restricted or wrapped.
