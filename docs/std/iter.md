# Module `std/iter`

```ts
import { Iter, Iterator, RangeIter, ArrayIter, RepeatIter } from "std/iter";
```

`std/iter` provides lazy, zero-intermediate-allocation iterators for numeric ranges, arrays, and repeated values. Unlike chaining eager `Array.filter().map()` calls, iterator consumers fuse filtering, mapping, folding, and short-circuit searches into a single pass without allocating intermediate arrays.

## The `Iterator<T>` interface

Custom iterators implement `Iterator<T>` by providing a mutable `next(mut this): T?` method that returns the next item or `null` once exhausted:

```ts
export interface Iterator<T> {
  next(mut this): T?;
}
```

## `Iter.range` and `RangeIter`

`Iter.range(start: i64, end: i64, step: i64 = 1): RangeIter` creates a lazy half-open integer range `[start, end)` advancing by `step` (positive or negative).

- `skip(n: usize): RangeIter` and `take(n: usize): RangeIter` narrow the range without allocating.
- `fold<Acc>(init: Acc, fn: (acc: Acc, item: i64) => Acc): Acc` reduces all elements in a single pass.
- `filterMap<U>(pred: (item: i64) => boolean, fn: (item: i64) => U): U[]` filters and maps in one fused pass.
- `any(pred)`, `all(pred)`, and `find(pred)` short-circuit as soon as the result is known.
- `count()`, `countWhere(pred)`, `forEach(fn)`, and `collect()` consume the remaining items.

```ts
import { Iter } from "std/iter";

function main(): void {
  let range = Iter.range(1, 20).skip(2).take(6);
  const sum = range.fold(0 as i64, (acc: i64, n: i64): i64 => acc + n);
  console.log(sum);

  let evens = Iter.range(0, 10).filterMap(
    (n: i64): boolean => n % 2 === 0,
    (n: i64): i64 => n * n,
  );
  console.log(evens.length);
}
```

## `ArrayIter<T>`

`new ArrayIter<T>(items: T[], start: usize = 0, limit: usize = 0)` creates a lazy cursor over an array (`T extends Clone`) with `O(1)` `skip(n)` and `take(n)` cursor adjustments, plus `fold`, `filterMap`, `any`, `all`, `find`, `count`, `countWhere`, `forEach`, and `collect`:

```ts
import { ArrayIter } from "std/iter";

function main(): void {
  let cursor = new ArrayIter<number>([10, 20, 30, 40, 50, 60]);
  cursor.skip(1);
  cursor.take(4);
  const scaled = cursor.filterMap(
    (n: number): boolean => n >= 30,
    (n: number): number => n * 2,
  );
  console.log(`${scaled.length}: ${scaled[0]}, ${scaled[1]}`);
}
```

## `RepeatIter<T>`

`new RepeatIter<T>(value: T, count: usize)` yields `count` clones of `value` lazily without allocating upfront until `next()` or `collect()` is called:

```ts
import { RepeatIter } from "std/iter";

function main(): void {
  let rep = new RepeatIter<string>("jolt", 3);
  const items = rep.collect();
  console.log(items.join("-"));
}
```
