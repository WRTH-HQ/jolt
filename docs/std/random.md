# Module `std/random`

```ts
import { Random } from "std/random";
```

`std/random` provides a fast, non-cryptographic pseudo-random number generator suitable for simulations, games, jitter, and randomized tests.

`Random.float(): number` returns a uniform floating-point number in the half-open interval `[0, 1)`. `Random.int(min: i64, max: i64): i64` returns a uniform integer in `[min, max)`, and `Random.bool(): boolean` returns an unbiased coin flip. Do not use `Random` for security-sensitive values such as tokens, keys, or nonces; use [`Crypto.randomBytes`](crypto.md#cryptographic-randomness-and-uuids) from `std/crypto` instead.

```ts
import { Random } from "std/random";

function rollDie(): i64 {
  return Random.int(1, 7);
}

function main(): void {
  console.log(rollDie());
}
```
