[← `std/process`](process.md) · [`std` Index](README.md) · Next: [`std/regex`](regex.md)

# Module `std/random`

```ts
import { random } from "std/random";
```

`std/random` provides a fast, non-cryptographic pseudo-random number generator suitable for simulations, games, jitter, and randomized tests.

`random(): number` returns a uniform floating-point number in the half-open interval $[0, 1)$. Do not use `random()` for security-sensitive values such as tokens, keys, or nonces; use [`randomBytes`](crypto.md#cryptographic-randomness) from `std/crypto` instead.

```ts
import { random } from "std/random";

function rollDie(): number {
  return Math.floor(random() * 6) + 1;
}

function main(): void {
  console.log(rollDie());
}
```
