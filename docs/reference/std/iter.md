# Module `std/iter`

Lazy, zero-intermediate-allocation iterators (`Iterator<T>`, `Iter.range`, `RangeIter`, `ArrayIter<T>`, `RepeatIter<T>`) that fuse filtering, mapping, folding, and short-circuit searches into a single pass. No dependency permission required.

## Import

```ts
import { ArrayIter, Iter, Iterator, RangeIter, RepeatIter } from "std/iter";
```

## Interfaces

### `Iterator<T>`

```ts
export interface Iterator<T> {
  next(mut this): T?;
}
```

Returns the next element or `null` once exhausted.

## Types & Methods

### `Iter` and `RangeIter`

| Signature | Description |
| --- | --- |
| `Iter.range(start: i64, end: i64, step: i64 = 1): RangeIter` | Creates a lazy half-open range `[start, end)` advancing by `step` (positive or negative) |
| `next(): i64?` | Yields next integer or `null` |
| `skip(n: usize): RangeIter` | Skips `n` items without allocating |
| `take(n: usize): RangeIter` | Caps remaining items to `n` without allocating |
| `fold<Acc>(init: Acc, fn: (acc: Acc, item: i64) => Acc): Acc` | Reduces elements in a single pass |
| `filterMap<U>(pred: (item: i64) => boolean, fn: (item: i64) => U): U[]` | Filters and maps in one fused pass |
| `any(pred)`, `all(pred)`, `find(pred)` | Short-circuiting predicate searches |
| `count()`, `countWhere(pred)`, `forEach(fn)`, `collect()` | Consumes remaining items |

### `ArrayIter<T>`

Lazy cursor over an array (`T extends Clone`) with `O(1)` cursor slicing.

| Signature | Description |
| --- | --- |
| `new ArrayIter<T>(items: T[], start: usize = 0, limit: usize = 0)` | Creates cursor over `items` |
| `next(): T?` | Yields next item or `null` |
| `skip(n: usize)`, `take(n: usize)` | Adjusts cursor bounds in `O(1)` without copying |
| `fold`, `filterMap`, `any`, `all`, `find`, `count`, `countWhere`, `forEach`, `collect` | Single-pass consumers |

### `RepeatIter<T>`

| Signature | Description |
| --- | --- |
| `new RepeatIter<T>(value: T, count: usize)` | Lazily yields `count` clones of `value` on demand |
| `next(): T?`, `collect(): T[]` | Yields items without upfront allocation |

## Example

```ts
import { ArrayIter, Iter, RepeatIter } from "std/iter";

function main(): void {
  let range = Iter.range(1, 20).skip(2).take(6);
  const sum = range.fold(0 as i64, (acc: i64, n: i64): i64 => acc + n);
  console.log(sum);

  let cursor = new ArrayIter<number>([10, 20, 30, 40, 50, 60]);
  cursor.skip(1);
  cursor.take(4);
  const scaled = cursor.filterMap(
    (n: number): boolean => n >= 30,
    (n: number): number => n * 2,
  );
  console.log(`${scaled.length}: ${scaled[0]}, ${scaled[1]}`);

  let rep = new RepeatIter<string>("jolt", 3);
  console.log(rep.collect().join("-"));
}
```
