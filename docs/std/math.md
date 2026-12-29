# Module `std/math`

```ts
import { BigInt, Float, Int, clamp, safe, wrap } from "std/math";
```

`std/math` provides standard mathematical constants and IEEE 754 floating-point and trigonometric functions (`Float`), unsigned integer number-theory helpers (`Int`), arbitrary-precision integers (`BigInt`), and the `wrap`, `clamp`, and `safe` namespaces for explicit integer overflow semantics.

## Constants (`Float`)

`Float` exposes double-precision (`number` / `f64`) constants for common mathematical values and IEEE 754 sentinels: `Float.PI`, `Float.TAU`, `Float.E`, `Float.LN2`, `Float.LN10`, `Float.LOG2E`, `Float.LOG10E`, `Float.SQRT2`, `Float.SQRT1_2`, `Float.EPSILON`, `Float.INFINITY`, `Float.NEG_INFINITY`, and `Float.NAN`.

## Floating-point and trigonometric functions (`Float`)

General numeric routines on `Float` include `abs`, `min`, `max`, `floor`, `ceil`, `round`, `trunc`, `fract`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `exp2`, `expm1`, `log`, `log2`, `log10`, `log1p`, `mulAdd(a, b, c)` (fused multiply-add), `copysign(magnitude, sign)`, `clamp(x, lo, hi)`, `lerp(a, b, t)`, `inverseLerp(a, b, value)`, and `smoothstep(edge0, edge1, x)`. Classification predicates `Float.isNaN`, `Float.isFinite`, and `Float.isInfinite` return `boolean`.

Trigonometric and hyperbolic functions operate in radians: `Float.sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y, x)`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, and `hypot(x, y)`. Convert between degrees and radians with `Float.degToRad(degrees)` and `Float.radToDeg(radians)`.

## Integer helpers (`Int`)

For unsigned 64-bit integers (`u64`), `Int.gcd(a, b)` computes the greatest common divisor, `Int.lcm(a, b)` computes the least common multiple, `Int.isPowerOfTwo(n)` checks whether `n` is a non-zero power of two, and `Int.nextPowerOfTwo(n)` returns the smallest power of two greater than or equal to `n`.

## Arbitrary-precision integers (`BigInt`)

`BigInt` represents arbitrary-precision signed integers backed by base-2^32 limbs, with `BigIntError` for fallible operations and `BigIntDivRem` (`{ quotient, remainder }`) for combined division and remainder.

- **Construction:** `new BigInt(value?)`, `BigInt.zero()`, `BigInt.one()`, `BigInt.from(n)` (any signed integer up to `i128`), `BigInt.fromUnsigned(n)` (any unsigned integer up to `u128`), `BigInt.fromNumber(n)`, `BigInt.parse(text, radix?)` (auto-detects `0x`, `0b`, `0o`, or decimal when `radix` is omitted; supports `_` separators and explicit radices 2 through 36), `BigInt.fromBytes(bytes, negative?)` (big-endian), and `BigInt.fromBytesLe(bytes, negative?)` (little-endian).
- **Arithmetic:** `add`, `sub`, `mul`, `divRem`, `div`, `rem`, `neg`, `abs`, `pow(exp)`, `modPow(exp, modulus)`, `gcd`, and `sqrt`.
- **Bitwise and shifts:** two's-complement `and`, `or`, `xor`, `not`, `shl`, `shr`, `bitLength`, and `bit(index)`.
- **Comparisons and predicates:** `compare`, `equals`, `lt`, `lte`, `gt`, `gte`, `isZero`, `isNegative`, `isPositive`, `isEven`, `isOdd`, and `sign`.
- **Formatting and conversion:** `toString()`, `toRadix(radix)` (bases 2 through 36), `toI64()`, `toU64()`, `toI128()`, `toU128()`, `toNumber()`, `toBytes()`, and `toBytesLe()`.

```ts
import { BigInt } from "std/math";

function main(): void {
  const m127 = BigInt.one().shl(127).sub(BigInt.one());
  const r = BigInt.from(3).modPow(m127.sub(BigInt.one()), m127);
  if (r.ok) {
    console.log(r.value.toString());
  }
}
```

## Overflow-mode arithmetic (`wrap`, `clamp`, `safe`)

Ordinary integer arithmetic in Jolt (`+`, `-`, `*`) always checks for overflow in debug and test builds rather than wrapping silently. When you intentionally want wrapping, saturating, or fallible integer arithmetic (such as in hash functions, checksums, or saturating signal processing), import `wrap`, `clamp`, or `safe`:

- `wrap.add(a, b)`, `wrap.sub(a, b)`, and `wrap.mul(a, b)` perform two's-complement wrapping arithmetic.
- `clamp.add(a, b)`, `clamp.sub(a, b)`, and `clamp.mul(a, b)` saturate at the type's minimum or maximum value instead of overflowing.
- `safe.add(a, b)`, `safe.sub(a, b)`, and `safe.mul(a, b)` return `T?`, yielding `null` if the operation overflows.
- `safe.div(a, b)` and `safe.rem(a, b)` return `T?`, yielding `null` on a zero divisor or signed `MIN / -1` overflow.

```ts
import { Float, Int, clamp, safe, wrap } from "std/math";

function main(): void {
  const a: u8 = 250;
  const b: u8 = 10;
  const wrapped: u8 = wrap.add(a, b);
  const saturated: u8 = clamp.add(a, b);
  const checked: u8? = safe.add(a, b);
  const divisor = Int.gcd(48, 18);
  const mid = Float.lerp(0.0, Float.PI, 0.5);

  console.log(`${wrapped} ${saturated} ${checked === null} ${divisor} ${mid}`);
}
```

See [Types: Numbers](../guide/types.md#numbers) and [Low-level programming: Integer arithmetic](../guide/low-level.md#integer-arithmetic) for the full numeric conversion and overflow rules.
