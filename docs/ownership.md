# Ownership in Jolt

Status: design sketch. Nothing here is implemented yet.

Jolt has no garbage collector, and it is memory safe. The aim of this design
is that a TypeScript developer does not have to write anything new to get
that: the code below is valid Jolt, and the compiler works out who owns what.

```ts
function birthday(user: User): void {
  user.age += 1;                 // the caller sees this, as in TypeScript
}

const ada: User = { name: "ada", age: 36 };
const same = ada;                // another name for the same object
birthday(same);
print(ada.age);                  // 37
```

There is one new keyword (`own`), which the compiler normally infers, and one
new method (`.clone()`). Types are described in [types.md](types.md).

## The model in three sentences

1. Every object has exactly one owner: the variable, field, or array slot
   that holds it. When the owner goes away, the object is freed.
2. Every other name for the object is an *alias*, and aliases work as they do
   in TypeScript.
3. When something *keeps* an object, it becomes the new owner and the old
   names stop working.

Numbers, booleans, enums, and strings are plain values. They are copied, and
none of the rules below apply to them.

## Rule 1: names are aliases

Assigning an object to another variable, passing it to a function, or reading
it out of an array gives you an alias. Changes made through an alias are
visible through every other name.

```ts
const first = users[0];          // alias into the array
first.age += 1;                  // changes the user inside `users`
print(users[0].age);             // sees the change
```

If the original name is never used again, the new name simply takes over as
the owner.

## Rule 2: keeping an object moves it

An object is *kept* when it is stored in a field, an array, or a map, or
captured by a callback that runs later. The keeper becomes the owner. The
name you passed in is dead from that point.

```ts
class Team {
  members: User[] = [];

  add(user: User): void {
    this.members.push(user);     // the team keeps `user`
  }
}

const team = new Team();
const ada: User = { name: "ada", age: 36 };
team.add(ada);                   // `ada` now belongs to `team`
print(ada.name);
// error: `ada` was moved into `team` on line 11, because `Team.add` keeps it
// help: read it from the team (`team.members[0].name`), or pass `ada.clone()`
```

The compiler infers from the body of `add` that it keeps `user`. Editor
tooling shows the inferred signature as `add(own user: User)`. You may write
`own` yourself, and you must write it where there is no body to infer from
(interface methods and function types).

You can only give away what you own:

```ts
team.add(users[0]);
// error: `users[0]` belongs to `users`
// help: `users[0].clone()` to copy it, or `users.shift()` to take it out
```

Returning a local object moves it out to the caller, which is always fine:

```ts
function makeUser(name: string): User {
  const u: User = { name, age: 0 };
  return u;
}
```

## Rule 3: many readers or one writer

While an alias is still going to be used, the object it points to cannot be
changed, moved, or freed through a different name. An alias stops counting
after its last use, not at the end of its scope.

```ts
const first = users[0];
users.push(grace);
// error: `users` is changed while `first` is still in use
// (growing the array may move its memory, leaving `first` pointing nowhere)
print(first.name);
```

In C this is a dangling pointer. In TypeScript the garbage collector hides
it. In Jolt it is a compile error. The fix is usually to reorder, or to copy
the value you need first (`const name = users[0].name`).

The same rule covers loops and function calls:

```ts
for (const u of users) {
  if (u.age > 100) users.push(u.clone());
  // error: `users` is changed while the loop is reading it
}

function transfer(from: Account, to: Account, amount: i64): void {
  from.balance -= amount;
  to.balance += amount;
}

transfer(a, b, 50);              // ok
transfer(a, a, 50);
// error: `transfer` changes both arguments, so they must be different objects
```

The compiler infers whether a function only reads a parameter or also writes
to it. Passing the same object twice is fine when the function only reads.
`Readonly<T>` states the read-only promise explicitly, as in TypeScript, and
here it applies to nested fields too.

## Rule 4: a function may return an alias to its arguments

Lookups and getters return an alias into what they were given, not a copy.

```ts
function oldest(users: User[]): User? {
  let best: User? = null;
  for (const u of users) {
    if (best === null || u.age > best.age) best = u;
  }
  return best;                   // an alias into `users`
}

const o = oldest(users);
if (o !== null) o.age = 0;       // changes the user inside `users`
```

- The result follows rule 3: `users` cannot be changed through another name
  while `o` is in use.
- The alias is writable if the caller could write to the argument.
- A function cannot return an alias to one of its own locals. Locals are
  returned by moving them (rule 2).
- A function must return the same kind of thing on every path: always an
  alias, or always a new object.

## Rule 5: fields and collections never hold aliases

Aliases live in local variables, parameters, and return values. Anything
stored in a field, array, map, or set is owned by it. This is what removes
lifetime annotations: no type ever contains a borrowed reference.

The practical effect is that operations building a new collection out of
existing objects either move the objects or copy them:

```ts
const adults = users.filter((u) => u.age >= 18);   // moves them out; `users` is used up
const adults2 = users.clone().filter((u) => u.age >= 18);   // `users` stays intact
const names = users.map((u) => u.name);            // fine: strings are copied
```

The same applies to `slice`, and to spread (`[...a, ...b]`, `{ ...user }`).

## Rule 6: callbacks follow the same rules

A callback that runs during the call just uses the variables around it. A
callback that is kept for later takes ownership of the objects it mentions.

```ts
let total = 0;
orders.forEach((o) => { total += o.amount; });   // runs now
print(total);

button.onClick(() => { print(ada.name); });      // kept for later: `ada` moves in
print(ada.name);
// error: `ada` was moved into the callback on line 5
```

A kept callback that changes a captured number or string also takes that
variable, so the two copies can never drift apart silently. To share a
counter with a later callback, use `Shared<T>` (rule 8).

## Rule 7: objects are freed when their owner's scope ends

This is deterministic and runs in reverse declaration order. There is nothing
to call and no `finally` to write.

```ts
function save(path: string, data: Bytes): void {
  const f = File.create(path);
  f.write(data);
}                                // `f` goes away here: the file is closed
```

## Rule 8: `Shared<T>` when one owner is not enough

Some data really has several owners: a config used by many services, a graph
node with several parents. `Shared<T>` gives TypeScript's behaviour at a
visible cost.

```ts
const config = new Shared(loadConfig());
server.config = config;          // both hold the same object
worker.config = config;
```

- **Cost:** a counter is updated when a `Shared<T>` is copied or dropped. The
  object is freed when the last holder goes away.
- **Reading** is direct. **Writing** goes through `.write(...)`, which checks
  at run time that nobody else is using the object.
- **Cycles** leak unless one side is a `Weak<T>`. Storing indices into an
  array is often simpler for graphs.

## A complete example

Apart from `Item?` in place of `Item | undefined`, this is ordinary
TypeScript.

```ts
type Item = { sku: string; qty: number };

class Inventory {
  items: Item[] = [];

  find(sku: string): Item? {
    for (const item of this.items) {
      if (item.sku === sku) return item;     // alias into `this.items`
    }
    return null;
  }

  receive(item: Item): void {
    const existing = this.find(item.sku);
    if (existing !== null) {
      existing.qty += item.qty;              // updates the stored item
    } else {
      this.items.push(item);                 // keeps `item`
    }
  }

  total(): number {
    let sum = 0;
    for (const item of this.items) sum += item.qty;
    return sum;
  }
}

function main(): void {
  const inv = new Inventory();
  const bolt: Item = { sku: "bolt-m4", qty: 100 };

  inv.receive(bolt);                         // `bolt` moves into `inv`
  inv.receive({ sku: "bolt-m4", qty: 50 });
  print(inv.total());                        // 150
  // print(bolt.qty);   // error: `bolt` was moved into `inv`
}                                            // `inv` freed: items and strings with it
```

## Where TypeScript habits stop working

These are the cases a TypeScript developer will hit. Each is a compile error
with a suggested fix, never a silent change in behaviour.

1. **Using an object after something kept it.** Clone it, read it back from
   the keeper, or use `Shared<T>`.
2. **Changing a collection while holding an alias into it**, including inside
   a loop over it.
3. **Passing the same object twice** to a function that writes to it.
4. **Expecting `filter`, `slice`, or spread to leave the source usable**
   without a clone.
5. **Objects that point at each other.** Use `Shared<T>` with `Weak<T>`, or
   indices.
6. **Two writable aliases into one array at computed positions**
   (`users[i]` and `users[j]`), which the compiler cannot prove are different.

## Safety checks beyond ownership

Always on, in every build mode:

- Array and string indexing is bounds checked.
- Integer overflow and failed `as` conversions stop the program.
- `null` can only be reached through `T?`, which must be checked first.
- Every variable is assigned before it is read.
- There is no `unsafe` block in ordinary code. Calls into C are declared in
  separate `extern` declarations.

## What the compiler has to do

For each function it computes a summary:

- for each parameter: only read, written to, or kept;
- for the result: a new object, or an alias of which parameters.

Summaries are inferred from function bodies, callees first, repeating until
stable for recursive functions. Inside each body the compiler tracks which
aliases are live and what they point into, and reports rule 2 and rule 3
violations.

This is more work than a design where borrows exist only as parameters. It
is the price of letting `const first = users[0]` and `find` behave as they do
in TypeScript.

## Open questions

- **Signatures without a body.** Interface methods and function types can
  declare `own` and `Readonly<T>`, but there is no syntax yet for "the result
  is an alias of this parameter".
- **Library boundaries.** A change to a function body can change its inferred
  summary and break callers. Exported functions may need to state their
  summary, or the compiler may need to flag changes.
- **Small copyable objects.** Whether a type like `Point` can opt in to being
  copied like a number.
- **Global variables.** Mutable globals bypass rule 3 and need to be banned or
  wrapped.
- **Threads and `async`.** Which values may cross to another thread or task.
