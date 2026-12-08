# Ownership in Jolt: parameter-only borrows

Status: design sketch. Nothing here is implemented yet.

Jolt looks like TypeScript but has no garbage collector. Memory safety comes
from eight rules. The central one is rule 3: a borrow exists only while a
function call is running. Because a borrow can never be stored, the language
has no reference types and no lifetime annotations.

## Rule 1: every value has one owner

Assigning, passing by value, or returning a value *moves* it. The old name
becomes unusable. Copying is explicit.

```ts
type User = { name: string; age: i32 };

const a: User = { name: "ada", age: 36 };
const b = a;            // move: `a` is gone
print(a.name);          // error: `a` was moved to `b` on line 4
const c = b.clone();    // explicit deep copy; `b` is still usable
const n = b.age;        // fine: i32 is a copy type, `b` is untouched
```

- **Copy types**: numbers, `bool`, `char`, and any type declared with
  `copy type`. Assignment copies them and the source stays usable.
- **Move types**: everything else, including `string`, `Array<T>`, and
  object types.
- **Fields**: you cannot move a single field out of a value
  (`const s = b.name` is an error). Clone it, or destructure the whole value
  with `const { name, age } = b`, which consumes `b`.
- **`const` is deep**: a `const` binding cannot be reassigned, have its fields
  changed, or be lent mutably. Use `let` for anything you will mutate. This
  differs from TypeScript, where `const` only protects the binding.

## Rule 2: parameters declare how they use the argument

There are three modes. The mode is written on the parameter, not in the type.

| Declaration      | Meaning                         | Caller writes | Caller keeps the value? |
| ---------------- | ------------------------------- | ------------- | ----------------------- |
| `user: User`     | read-only borrow (the default)  | `f(u)`        | yes                     |
| `mut user: User` | exclusive, mutable borrow       | `f(mut u)`    | yes, possibly changed   |
| `own user: User` | takes ownership                 | `f(u)`        | no, `u` is moved        |

```ts
function greet(user: User): string {
  return `hello ${user.name}`;       // builds a new, owned string
}

function birthday(mut user: User): void {
  user.age += 1;
}

function archive(own user: User): void {
  store.insert(user);                // `user` is ours, so we can move it on
}

let u: User = { name: "ada", age: 36 };
greet(u);             // lent read-only
birthday(mut u);      // lent exclusively; the call site says so
archive(u);           // moved in
greet(u);             // error: `u` was moved into `archive` on line 16
```

What the function body may do with each mode:

- **Read borrow**: read it and lend it onward read-only. No mutation, no
  moving.
- **`mut` borrow**: read, mutate, replace the whole value, and lend it onward
  in either mode. It cannot be moved out, because the caller expects a valid
  value back. Use `swap` or `replace` to take the old value and leave a new
  one.
- **`own`**: it is an ordinary local. Anything goes.

Methods declare the mode of `this` the same way, using TypeScript's explicit
`this` parameter:

```ts
class Counter {
  count: i32 = 0;

  value(): i32 { return this.count; }          // read borrow of this
  bump(mut this): void { this.count += 1; }    // exclusive borrow of this
  finish(own this): i32 { return this.count; } // consumes the counter
}
```

The receiver is lent implicitly (`c.bump()`, not `mut c.bump()`), but `c` must
be a `let` binding to call a `mut this` method.

## Rule 3: borrows are second-class

A borrowed parameter cannot be:

- stored in a field or a collection,
- returned,
- captured by a closure that outlives the call.

Fields always hold owned values, and return values are always owned.

```ts
type Cache = { latest: User };

function remember(mut cache: Cache, user: User): void {
  cache.latest = user;
  // error: `user` is borrowed, and storing it needs ownership
  // fix: declare `own user: User`, or store `user.clone()`
}

function older(a: User, b: User): User {
  return a.age > b.age ? a : b;
  // error: cannot return a borrowed parameter
  // fix: return a clone, take both as `own`, or return which one won
}
```

This rule is what removes lifetimes. A borrow never outlives the call that
created it, so the compiler never has to work out how long one lives.

## Rule 4: a `mut` borrow is exclusive

Within one call, a `mut` argument must not overlap any other argument.

```ts
function transfer(mut from: Account, mut to: Account, amount: i64): void {
  from.balance -= amount;
  to.balance += amount;
}

transfer(mut a, mut b, 50);                    // ok: different variables
transfer(mut a, mut a, 50);                    // error: `a` lent exclusively twice
merge(mut bank.checking, bank.savings);        // ok: disjoint fields
audit(mut bank, bank.savings);                 // error: `bank.savings` is inside `mut bank`
transfer(mut accts[i], mut accts[j], 50);      // error: cannot prove i != j
```

For the last case the standard library provides safe helpers such as
`accts.swap(i, j)` and `accts.pair(i, j, (x, y) => ...)`, which check
`i != j` at run time.

Because of rule 3, the arguments of a single call are the only place two names
can reach the same memory. The alias check is therefore local to each call
expression. Inside `transfer`, the compiler can assume `from` and `to` are
distinct without any further analysis.

## Rule 5: loops and closures are scoped borrows

A `for...of` body is treated like a function called once per element. The
collection is lent for the whole loop.

```ts
let users: Array<User> = loadUsers();

for (const u of users) {       // `u` is a read borrow of each element
  print(u.name);
  users.push(u.clone());       // error: `users` is lent to the loop
}

for (mut u of users) { u.age += 1; }    // exclusive borrow of each element
for (own u of users) { archive(u); }    // consumes `users`
```

Closures follow from where they appear:

- **A closure written directly as an argument** runs during the call, so it
  borrows what it uses. Its captures count as extra arguments for rule 4.
- **A closure anywhere else** (stored in a variable, returned, passed to an
  `own` parameter) might outlive the scope, so its captures are moved or
  copied into it.

```ts
let total: i64 = 0;
orders.forEach((o) => { total += o.amount; });   // borrows `total` for the call
print(total);                                    // borrow is over

orders.forEach((o) => { orders.push(o.clone()); });
// error: `orders` is lent to `forEach` and also captured mutably

function counter(): () => i32 {
  let n = 0;
  return () => { n += 1; return n; };   // escapes, so `n` moves into the closure
}
```

## Rule 6: reaching inside a container

Since nothing can return a borrow, `get` style accessors cannot hand out a
reference. The options, cheapest first:

1. **Use the place directly.** `greet(users[0])` lends the element in place
   for the duration of the call. `users[0].age += 1` mutates it in place.
2. **Copy types come out by copy.** `const age = users[0].age` is free.
3. **Scoped access through a callback.**
   `cache.with(key, (v) => render(v))` lends `v` to the closure.
4. **Return an index or key** instead of the element, then use option 1.
5. **Clone** when you need your own value.

## Rule 7: values are destroyed when their owner's scope ends

Destruction is deterministic and runs in reverse declaration order. A moved
value is destroyed by its new owner, never twice.

```ts
function save(path: string, data: Bytes): void {
  const f = File.create(path);    // `f` owns the handle
  f.write(data);
}                                 // `f` dropped here: file closed, no `finally`
```

## Rule 8: shared ownership is opt-in

Trees with parent links, graphs, and caches shared between owners do not fit
single ownership. They use library types, and the cost is visible in the type:

- `Box<T>`: owned heap allocation, for recursive types.
- `Rc<T>` and `Weak<T>`: reference counted, read-only sharing.
- Indices into an `Array<T>`: the recommended way to build graphs.

## A complete example

```ts
type Item = { sku: string; qty: i32 };
type Inventory = { items: Array<Item> };

// Returns an index, not a reference (rule 6, option 4).
function find(inv: Inventory, sku: string): usize | null {
  for (let i = 0; i < inv.items.length; i++) {
    if (inv.items[i].sku === sku) return i;
  }
  return null;
}

function receive(mut inv: Inventory, own item: Item): void {
  const i = find(inv, item.sku);     // `inv` lent onward read-only
  if (i === null) {
    inv.items.push(item);            // `item` moves into the array
  } else {
    inv.items[i].qty += item.qty;    // i32 is copied
  }                                  // on this branch `item` is dropped here
}

function total(inv: Inventory): i32 {
  let sum: i32 = 0;
  for (const item of inv.items) sum += item.qty;
  return sum;
}

function main(): void {
  let inv: Inventory = { items: [] };
  const bolt: Item = { sku: "bolt-m4", qty: 100 };

  receive(mut inv, bolt);                          // `bolt` moved in
  receive(mut inv, { sku: "bolt-m4", qty: 50 });
  print(total(inv));                               // 150
  // print(bolt.qty);   // error: `bolt` was moved into `receive`
}                                                  // `inv` dropped: all memory freed
```

## What the checker has to do

1. **Move tracking.** For each local, track whether it is initialized or
   moved at each point. A value moved on one branch of an `if` is unusable
   after the `if`.
2. **Mode checking.** Read borrows are not mutated or moved. `mut` borrows are
   not moved. A `mut` argument is rooted in a `let` binding or a `mut`/`own`
   parameter.
3. **Overlap checking.** For each call, compare the argument paths and closure
   captures. A `mut` path must not be a prefix of, or equal to, any other
   path in the same call.
4. **Loop freezing.** A collection is lent for the body of its `for...of`.

There is no lifetime inference, no region solving, and no annotations to
check.

## What this design gives up

- **No stored views.** There is no string slice or array slice type that can
  live in a variable or field. Substrings are copies, or are passed straight
  to a function.
- **No external iterators that borrow.** Iteration is `for...of` and callback
  methods (`forEach`, `map`, `filter`), which the compiler can inline.
- **More clones than Rust** when a function wants to return part of its
  input.

## Open questions

- **Projections.** Hylo solves the "return part of the input" problem with
  accessors that yield a borrow for a scope. This would remove most of the
  clones above and is the most valuable later addition.
- **Local aliases.** Whether `const u = users[0]` can be a scoped borrow
  rather than an error.
- **Closures stored in locals.** These currently move their captures, which is
  stricter than necessary when the closure never leaves the scope.
- **Closures that mutate captures.** Whether a callback parameter must be
  declared `mut f` for the callee to call a closure that mutates its captures.
- **Global state.** Mutable globals break the per-call alias check, so they
  need to be banned or wrapped.
- **Threads.** Which types may cross a thread boundary.
