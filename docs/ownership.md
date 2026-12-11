# Ownership in Jolt

Status: being built. The compiler lends an object to the function it is
passed to, moves one that is returned or kept, and reports a use after a
move. It works out which parameters a function changes, checks the
arguments of a call against each other, lets a function return a borrow of
what it is passed, and protects an object while a `const` that is a second
name for it, or for a borrowed result, is in use; nothing else here is
checked yet. See [where the work stands](roadmap.md#where-the-work-stands).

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
| View or iterator held in a local or passed as an argument | Yes |
| Field of an object or class             | No: fields own their values |
| Element of an array, `Map` or `Set`     | No: collections own their values |
| Closure that is kept                    | No: it owns what it uses |
| Task that is not awaited where it is created  | No: it owns what it uses |

Two words are used throughout:

- **Kept** means a value outlives the place it was made: it is returned,
  stored in a field or a collection, sent on a channel, or captured by
  something that is itself kept.
- **A value that holds a borrow** is a view (`buffer.view(0, 4)`), an
  iterator (`map.keys()`) or a closure that borrows. Such a value may be a
  local or an argument, and a view or iterator may be a function's result.
  It is never kept.

## Rule 1: every object has one owner

An object is created with one owner. Declaring a new variable from it
(`const b = a` or `let b = a`) moves ownership to the new variable, and the
old name is no longer usable. Copied types copy instead, and `.clone()`
makes a separate object.

```ts
let x = 5;
let y = x;                // numbers are copied: `x` still works

type User = { name: string; age: number };

const a: User = { name: "ada", age: 36 };
const b = a;              // moved: `b` owns the object, `a` is no longer usable
b.age += 1;
const c = b.clone();      // a separate object: `b` and `c` both work

const n = b.age;          // numbers are copied
const s = b.name;         // strings are copied
```

- **Copied**: `number`, sized numbers, `boolean`, `string`, `null`, and the
  small handle types `Shared<T>`, `Channel<T>`, `Handle<T>`, `StringPos` and
  `Ptr<T>`. `clone()` on one of these gives the value itself, so a function
  written for any type can copy what it is given.
- **Borrowed or moved**: objects, arrays, tuples, `Map`, `Set`, class
  instances, closures. Rule 2 says which.
- **`const` and `let`** mean what they mean in TypeScript. `const` stops the
  name from being reassigned; it does not freeze the object's fields.
- **A `const` at module level is the exception**: it is read-only all the
  way down. Nothing may change it or move it, so every task can read it
  safely. There is no global mutable state; see [projects](projects.md).
- **A variable is an owner or a borrow for its whole life**, decided where
  it is declared. Assigning to an owner moves the new value in and frees the
  old one, so `owner = registry.get(1)!` is an error that suggests
  `.clone()`. A borrow can be pointed at another object, as in
  `cur = cur.next`. A parameter that holds an object cannot be reassigned.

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

All of this is valid TypeScript, and as in TypeScript every name for an
object sees the same object.

A variable declared from another whole variable (`const next = job` or
`let current = job`) always moves the object into the new name, and the
first name is used up from that line on. To keep both, write `.clone()`.

```ts
const next = job;                 // moves `job` into `next`
console.log(job.id);              // error: `job` moved into `next`

const copy = next.clone();        // explicit copy: `next` and `copy` both work
```

A `const` declared from a field (`app.config`), an element (`users[0]`), a
view (`View<T>`, `mut arr`), or a borrowed call result (`registry.get(42)`)
borrows that place instead of moving it, unless the name is kept (which
moves out of an owned source), has a wider type (`const maybe: User? =
order.customer`), or is declared with a choice between objects
(`const chosen = first ? a : b`). A `let` always owns its value.

**Moving out of what you own.** One principle covers every way of taking a
value out of another: you may move out of what you own, and that uses it up.

| Code | Allowed when | Afterwards |
| ---- | ------------ | ---------- |
| `return order.customer`, `store.push(order.customer)` | `order` is owned | `order` is used up; its other fields are freed |
| `{ ...order }`, `const { id, ...rest } = order` | `order` is owned | `order` is used up |
| `for (const u of users) store.push(u)` | `users` is owned | `users` is used up |
| `[...a, ...b]`, `a.concat(b)` on arrays of objects | `a` and `b` are owned | both are used up |

A moved object is gone from its name on every way through the code that
follows the move. One moved inside an `if` is not usable after the `if`,
and one moved inside a loop is not usable in the loop's next turn. A `let`
can be given a new object after its old one moved, and is usable again
from there.

```ts
let draft: User = { name: "ada", age: 36 };
if (ready) cache.latest = draft;
console.log(draft.name);        // error: `draft` may have moved into `cache.latest`
draft = { name: "bob", age: 41 };
console.log(draft.name);        // fine: `draft` holds a new object
```

An object picked with `? :` or `??` is used from the side that is picked.
It is lent, changed, moved or returned as a name is, and no copy is made.
Which side is picked is known only when the program runs, so every rule
holds for each side:

```ts
birthday(a.age > b.age ? a : b);      // lends `a` or `b`, and changes it
team.lead = a.age > b.age ? a : b;    // moves `a` or `b`
console.log(a.name);                  // error: `a` may have moved into `team.lead`
```

A function that keeps part of a parameter keeps the parameter: the whole
argument moves in, and what the function does not keep is freed.

```ts
function adopt(cache: Cache, order: Order): void {
  cache.latest = order.customer;     // `order` is `own`
}
```

Something borrowed (a parameter that is not `own`, `this`, a field reached
through either, the result of `get` or `find`) cannot be moved out of. Two
methods take from a place without using up its owner:

- `this.users.drain()` gives the whole array and leaves an empty one.
- `this.job.take()` gives the value of an optional field and leaves `null`.
  It is written on the field or owning variable itself, never on a parameter
  or on the result of a call.

Fields that are numbers, strings or other copied types are copied, not
moved, so `{ ...settings, verbose: true }` leaves `settings` usable when
every field is one of those.

### `mut` and `own`

The modes have names, `mut` and `own`, for the places where there is no code
for the compiler to read. An unmarked parameter there is a read borrow.

```ts
interface Sink {
  write(mut this, own chunk: Bytes): void;     // an interface method
}

class Button {
  onClick: mut (event: ClickEvent) => void;    // a function stored in a field
}

@extern("C")
declare function free(own p: Ptr<u8>): void;   // a C function
```

One more case needs the word: a function that takes an argument over and
hands it, or part of it, back. Returning part of a parameter is a borrow
(rule 3), so taking it instead is something you say:

```ts
function unwrap(own order: Order): Customer {
  return order.customer;          // moves out; the rest of `order` is freed
}

function normalize(own u: User): User {
  if (u.name === "") u.name = "anon";
  return u;                       // the caller gets its object back
}
```

Everywhere else they are inferred, and you do not write them:

- **Functions and methods**, including the mode of `this`.
- **Local variables.**
- **Callbacks passed as arguments.** The callback's modes come from the
  closure you pass, so one `forEach` serves closures that read each element
  and closures that change it.

```ts
users.forEach((u) => console.log(u.name));     // reads each user
users.forEach((u) => { u.age += 1; });         // changes each user in place
```

The editor shows the inferred mode on hover and as an inline hint at calls
that move a value. You may still write `mut` or `own` on any parameter; the
compiler then checks the body against it. Library authors do this on the
functions whose behaviour they want to promise.

A written mode is a promise to the caller, and it holds whatever the body
does today:

- **`own` always takes the argument.** The caller's name is used up by the
  call, also where the body only reads the parameter. The function owns
  the object, so it may give the parameter a new one; a parameter that is
  not written `own` cannot be given a new object.
- **`mut` always counts as a change.** [Rule 5](#rule-5-while-a-borrow-is-in-use-its-source-is-protected)
  treats the call as one that changes the argument, also where the body
  only reads it.
- **A `mut` parameter is borrowed, so the body cannot keep it.** The error
  is `moved-out-of-borrow`, and its help is to write `own`:

```ts
function rename(mut user: User, name: string): void {
  user.name = name;                 // fine: `mut` lets it change `user`
}

function adopt(cache: Cache, mut user: User): void {
  cache.latest = user;              // error: `user` is written `mut`, so
                                    //        `adopt` borrows it
                                    // help: write `own`
}
```

- **`ref` before a result type is checked the same way.** Every `return`
  of the function gives a borrow, and one that gives an object of the
  function's own is `mixed-result`.
- **A mode says how an object is used.** On a number, a string or any
  other value that is copied, it changes nothing.

`mut`, `own` and `ref` are special only in those positions: before a
parameter name, and before a result type. Anywhere else they are ordinary
names, so existing code with a variable called `ref` still compiles.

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
  A name for the result, as in `const u = older(x, y)`, is a second name
  for a part of `x` or of `y`, and [rule 5](#rule-5-while-a-borrow-is-in-use-its-source-is-protected)
  protects both while `u` is in use. A function returns such a name as a
  borrow only when it was passed everything the name can borrow from. With
  `const u = older(x, mine)`, where `mine` is the function's own,
  `return u` would keep a borrowed object.
- **A result with no name is borrowed where the call stands.** It can be
  passed on, changed through or returned at once:
  `rename(older(x, y), "ada")`, `older(x, y).age += 1` and
  `return older(x, y)`. It is in use from the call to that one use. What is
  worked out in between may read what it borrows from and may not change
  it, so `older(x, y).name = x.name` is fine and
  `show(older(x, y), reset(x))` is an error when `reset` changes `x`.
- **Only an object is borrowed.** A string or a number read out of a
  parameter, as in `return user.name`, is a copy. `null` is no object, so a
  function can return `null` on one path and a borrow on another.
- **A borrow can stand where the result may be `null`.** A function
  whose result is a `T?` returns `null` on one path and a borrow of an
  object on another, as `get` above does, and the object is not copied
  into the result. `find`, `at` and `Map.get` are such functions. Its
  result is checked for `null` like any `T?`, and after the check it is
  the object where it is kept.
- **A borrowed result cannot be kept.** Storing it in a field, putting it
  in a new object, returning it from a function that owns its source or
  passing it to a function that keeps it would move an object that is
  still where it was. The error is `moved-out-of-borrow`, and its help is
  `.clone()`:

```ts
cache.latest = older(x, y);           // error: what `older` returns is borrowed
cache.latest = older(x, y).clone();   // ok: a copy
```

- **Changing through the result needs the right to change the source.**
  `u.age += 1` is allowed because `registry` may be changed here.
- **To hand over ownership instead**, mark the parameter `own`, or return a
  new object.
- **A function that calls itself follows the same rule.** What the call of
  itself returns is a part of what that call was passed.
- **What a closure returns borrows from the closure**, and so from
  everything the closure captured. With `const first = () => users[0]`, the
  result of `first()` keeps `users` protected for as long as it is in use.
- **Destructuring follows the same rule.** `const { name, address } = f()`
  gives owned names when `f` returns an owned object and borrows when it
  returns a borrow.
- **In a signature with no body**, a borrowed result is written `ref`:
  `get(id: u64): ref User?`. An unmarked result is owned. A `ref` result is
  assumed to borrow from every parameter that is not `own`, so all of them
  are protected while it is in use.
- **A result is borrowed on every path or owned on every path.** Mixing the
  two is the compile error `mixed-result`, which suggests `.clone()`:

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
  kept until `first` is last used. An object made for a call whose result
  can be a part of it, as in `older(makeUser(), ann)`, is kept until the
  block the call stands in ends. The function that made it owns it, so
  the result cannot be returned or stored.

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

A second name for a field borrows the object where it lies, inside the
object that holds it, and protects that field the same way:

```ts
const home = user.home;
user.home = { city: "oslo" };     // error: `user.home` is changed while
console.log(home.city);           //        `home` borrows it

const cfg = app.config;
cfg.retries += 1;                 // `cfg` is a `mut` borrow of `app.config`
console.log(app.name);            // ok: another field of `app`
console.log(app.config.retries);  // error: `app.config` is used while `cfg`
cfg.retries += 1;                 //        borrows it to change it
```

A name declared from a borrowed field or result works with its leave. After
`const lead = team.lead` and `const home = lead.home`, a change through
`home` is allowed while `lead` is in use. A change through `lead` is not
allowed while `home` is.

**Narrowing ends when the value might have changed.** After
`if (typeof s.v === "string")` or `if (s.nick !== null)`, the compiler
treats the value as checked only until the next change to it, or to anything
that contains it. Passing it to a function that changes it counts, and
passing it to one that only reads it does not. A change through one name
for an object counts for every name of it, and a check through one name
is a check of that name only.
Narrowing applies to variables and plain fields only. A getter or a method
call is run again each time, so `if (x.current !== null) x.current.name`
does not narrow when `current` is a getter; give the value a name first.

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

A function that only reads two parameters can be passed one object for
both: `same(a, a)` is fine when `same` changes neither. A function that
keeps one of them cannot, because the object would be moved and lent in
one call. Two names for one object are one object here: after
`const savings = bank.savings`, `audit(bank, savings)` is the same error as
`audit(bank, bank.savings)`.

The arguments of a call are worked out from left to right, and the call
starts after the last of them. A function uses what it is lent from the
moment it starts, so an argument cannot move an object that an argument
before it passes:

```ts
show(user, { lead: user });           // error: `user` has moved into the new
                                      //        object when `show` starts
show(user, { lead: user.clone() });   // ok
```

Nor can an argument give an object that an argument before it passes a
new value, and the value assigned to a field cannot replace the object the
field is in. Both are `borrowed-while-changed`:

```ts
show(team.lead, swapLead(team));      // error: `swapLead` can replace `team.lead`
                                      //        before `show` starts
team.lead.age = swapLead(team);       // error: `team.lead` can be replaced while
                                      //        the value for its field is worked out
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

`map.keys()`, `map.values()`, `array.entries()` and the like give iterators.
An iterator borrows its collection, so it can be used in a `for...of` or a
method chain, or held in a local, and the collection cannot be changed until
its last use. It cannot be stored in a field.

### Closures

A closure uses the variables around it where they are, for as long as the
closure itself is only a local or an argument. A closure that is kept owns
what it uses instead.

A local closure is a `const` declared with a function, with or without a
type, or a function declared inside another function. A `const` declared
with the name of a function is a second name for that function. A local
closure uses what is declared above it, and is called from the line that
declares it on; it may call itself.

A function is kept where a place takes it as a value: a `return`, a `let`
or an assignment. A variable that holds a function is called like any
function, and so is the function that a call returns, as in `adder(2)(3)`.

```ts
const user = loadUser();
const greet = () => console.log(user.name);    // uses `user` when it is called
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

**A closure is an object, and calling it is a method call.** The variables
it captured are its fields. Like any method, the call reads the object,
changes it, or uses it up, and the compiler works out which from the body:

| The body | The call is | So the closure can be called |
| -------- | ----------- | ---------------------------- |
| Only reads what it captured | a read | Any number of times, by several tasks at once |
| Changes something it captured | `mut` | Any number of times, one call at a time |
| Gives something it captured away | `own` | Once |

Everything else about closures follows from the rules that already apply to
objects:

- **Calling a local closure does to its variables what its body does**, at
  the call and not before. If `bump` changes `total`, then calling `bump()`
  changes `total`, and a closure that calls `bump` is a `mut` closure too.
  Between two calls the variables are free: the code around the closure
  reads them, changes them and moves them as if the closure were not
  there, and each call is checked against what was done before it.
- **A kept closure is held like any other object.** The variable it is
  stored in owns it. It moves when it is returned, stored or assigned to
  another variable (`const same = next`), and a function that takes it as a
  callback borrows it for the call. A call of a `mut` closure changes it,
  so the call is refused while a borrow of the closure is in use, as a
  change to any borrowed object is (rule 5).
- **A function has no text and nothing to compare.** Printing one, joining
  it into a string and `===` between two are errors.
- **A closure that uses two names for one object is passed both.** A call
  of it is refused when the closure changes or keeps the object through
  either name, as a call that is passed one object twice is (rule 5). The
  same holds for a variable the closure uses that the call also passes.
- **A second call to an `own` closure is a use after move.** Such a
  closure is passed only to a function that calls its callback once at
  most on every way through its code, and what the closure gives away has
  moved once the closure is passed.
- **Two tasks cannot both call a `mut` closure**, because two tasks cannot
  both change one object (rule B in [concurrency](concurrency.md)).
- **What a call returns borrows from the closure.** A borrowed result, or a
  promise still running the closure's body, keeps the closure in use, in the
  call's mode, until the result is finished with.
- **A function that takes a callback is checked together with the closure
  it is given.** What the function does to an object it hands to its
  callback is what the callback does to it: `each` below changes `user`
  when it is passed a closure that changes what it is handed, and only reads
  `user` when the closure only reads. The error is reported at the call
  that passed the closure. Inside `each` the callback can be any function,
  so there an object handed to it counts as changed.
- **A call that is passed a closure is passed the closure's variables
  too.** The function can call the closure at any point, so an object that
  the call lends to the function, and that the closure itself changes or
  keeps, is one object passed twice (rule 5). Two closures passed to one
  call can change the same object: the function runs one at a time and
  holds nothing of theirs in between.

```ts
let count = 0;
const show = () => console.log(count);
count += 1;                  // fine: `show` is not running
show();                      // prints 1

const user = loadUser();
const greet = () => console.log(user.name);
team.lead = user;            // `user` moves
greet();                     // error: `greet` uses `user`, which has moved

const lead = team.lead;
const older = () => { lead.age = team.lead.age + 1; };
older();                     // error: `lead` and `team.lead` name one object,
                             //        and `older` changes it through one
```

```ts
function twice(make: () => number): number {
  return make() + make();
}

const next = counter();
console.log(next(), next());   // 1 2
console.log(twice(next));      // 7: `next` is lent to `twice` for the call

const moved = next;            // moves the closure to `moved`
next();                        // error: `next` moved into `moved`
console.log(moved());
```

```ts
function each(user: User, visit: (u: User) => void) {
  visit(user);
}

const team = loadTeam();
const lead = team.lead;
each(team.lead, (u) => console.log(u.name));   // fine: this call only reads `team.lead`
each(team.lead, (u) => { u.age += 1; });       // error: this call changes `team.lead`
console.log(lead.age);                         //        while `lead` borrows it

each(team.lead, () => { team.lead.age += 1; }); // error: `each` is passed `team.lead` with
                                                //        a closure that changes it
```

A closure runs later than the line that declares it, so what that line knew
about a variable that can change is not known inside: a `let` that was
checked for `null` outside is checked again in the closure. What was
checked about a `const` still holds. The other way round, a call of a
closure that gives a variable a new value ends what was checked about it.

```ts
const report = buildReport();
[1, 2].forEach(() => upload(report));
// error: this closure gives `report` away, so it can run once,
//        and `forEach` calls it for every element

async function parallelEach<T>(items: T[], fn: (x: T) => void): Promise<void> {
  await Promise.all(items.map((x) => spawn(() => fn(x))));
}

let sum = 0;
await parallelEach(orders, (o) => { sum += o.amount; });
// error: this closure changes `sum`, and `parallelEach` calls it from
//        several tasks at once
// help: use a `Shared`
```

**Function types say which kind they hold**, with the same words used for
parameters. An unmarked function type is a closure that only reads.

```ts
class Button {
  label: () => string;                 // only reads: any task may call it
  onClick: mut (e: ClickEvent) => void;     // may change its own state
}

const jobs = new Channel<own () => void>(16);   // each job runs once
```

- Calling `button.onClick(e)` changes `button`, as calling any `mut` method
  of a field would.
- A closure that only reads and is kept never changes, so it is shared like
  a string: copies are cheap, and many tasks can hold and call the same one.
  This is what a table of request handlers is made of.
- A module-level `const` is read-only, so the functions in it can only be
  the reading kind.
- On a parameter or result of a function that has a body, the word is
  inferred like every other mode. `counter` above returns a `mut` closure
  without saying so.

Two more rules are specific to closures.

**A borrow handed to a callback stays inside the callback.** The callback
may not return it or assign it to a variable declared outside. Otherwise it
would outlive the call that lent it.

```ts
let oldest: User? = null;
users.forEach((u) => { if (oldest === null || u.age > oldest.age) oldest = u; });
// error: `u` is borrowed for this call only and cannot be stored in `oldest`
// help: use a `for...of` loop, where the borrow lasts as long as `users` is unchanged

const cities = users.map((u) => u.address);
// error: `u.address` is borrowed, and the new array would have to own it
// help: `u.address.clone()`, or `u.address.city` if a string is enough
```

The second error is a real cost of having no borrows in collections: `map`
can build an array of numbers, strings or new objects, but not an array of
pointers into another array. One exception exists for tasks and is described
under rule A in [concurrency](concurrency.md).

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

- It takes whole variables, never a copy of one field. A kept closure that
  reads `this.count` needs all of `this`, which a method cannot give away.
- The variable of a `for` loop is a new variable each time round, as in
  JavaScript, so a closure kept inside the loop takes that round's value.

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
   recursive groups are solved by repeating until nothing changes. A
   closure's call mode is found the same way, from what its body does to the
   variables it captured. Generic functions, and functions that take a
   callback, are inferred once per concrete type or closure they are
   compiled for.
2. **Move tracking.** For each owner, track whether it is usable or moved at
   each point. An object moved on one branch of an `if` is unusable after it.
3. **Borrow tracking.** For each borrow, record what it borrows from and
   where it is last used. Reject any use of the source in between that rule 5
   forbids. A call's result borrows from the arguments the callee says it
   may come from.
4. **Keep check.** A borrow never flows into a field, a collection, or a
   closure or task that is kept.

Each function is checked alone, against a short summary of every function
it calls: the mode of each parameter and which parameters the result borrows
from. The compiler builds the summaries; no one writes them. A function that
takes a callback has no summary of its own for that parameter: it is checked
again with each closure it is given. There are no lifetime parameters,
because rule 4 keeps borrows out of fields and collections.

## What this design gives up compared to Rust

- **No borrows in fields.** A struct cannot hold a view into someone else's
  data, so there are no borrowing iterator objects and no parser that points
  into its input. These use `Shared<T>`, indices, or own their data.
- **Modes are not visible in the code.** `process(order)` may read, change or
  consume `order`; the editor shows which.
- **Changing a function's body can change what callers may do**, because
  modes are inferred. This normally shows as a compile error at the caller.
  One case is silent: if a function starts keeping an argument that the
  caller never used again, the caller still compiles, and the value is now
  cleaned up by the function instead of at the end of the caller's scope.
  Writing the mode on a function pins it.
- **Callbacks cannot hand back part of what they were lent**, and closures
  that are kept cannot share variables with the code around them. Event
  handlers that update their owner's state need a `Shared`, a `Pool` handle
  or a channel.
- **An error about a closure can come from inside the function it was passed
  to.** The message is shown at the caller, but its cause is a line in the
  other function. Jolt turns down Zig-style generics for this reason and
  accepts it for closures, because the alternative is writing the mode on
  every callback parameter.

## Open questions

- **Borrows inside other values.** A borrowed result may be optional
  (`User?`). Whether it may also sit in a tuple or a `Result`.
- **Partial borrows across calls.** Whether calling a method that touches
  one field should leave the object's other fields free to use. Without it,
  `for (const x of this.items) this.count(x)` is rejected.
- **Swapping a value in a field.** `take()` covers optional fields and
  `drain()` covers arrays. Whether a general "put this in and give me the old
  one" is needed for tree rotations and similar code.
