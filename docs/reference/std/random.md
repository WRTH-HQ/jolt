# Module `std/random`

Fast, non-cryptographic pseudo-random number generator for simulations, games, jitter, and randomized testing. No dependency permission required.

For cryptographic randomness (tokens, keys, salts, nonces), use [`Crypto.randomBytes`](crypto.md) from `std/crypto`.

## Import

```ts
import { Random } from "std/random";
```

## Functions & Methods

### `Random`

| Signature | Description |
| --- | --- |
| `Random.float(): number` | Uniform `f64` in the half-open interval `[0, 1)` |
| `Random.int(min: i64, max: i64): i64` | Uniform integer in `[min, max)` |
| `Random.bool(): boolean` | Unbiased random boolean |

## Example

```ts
import { Random } from "std/random";

function rollDie(): i64 {
  return Random.int(1, 7);
}

function main(): void {
  console.log(`${rollDie()} ${Random.bool()} ${Random.float()}`);
}
```
