[← `std/process`](process.md) · [`std` Index](README.md) · [`std/regex` →](regex.md)

# Module `std/random`

```ts
import { random } from "std/random";
```

Fast non-cryptographic pseudo-random number generation.

---

## Functions

| Signature | Description |
| --- | --- |
| `random(): number` | Returns a uniform floating-point number in the half-open interval $[0, 1)$. |

> **Security note:** Do not use `std/random` for tokens, keys, nonces, or passwords. Use [`randomBytes`](crypto.md#cryptographic-randomness) from `std/crypto` instead.

---

## Example

```ts
import { random } from "std/random";

function rollDie(): number {
  return Math.floor(random() * 6) + 1;
}

function main(): void {
  console.log(rollDie());
}
```

---

## See Also

- [`std/crypto`](crypto.md) — OS-backed cryptographic randomness (`randomBytes`)
