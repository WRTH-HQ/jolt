[← `std/json`](json.md) · [`std` Index](README.md) · [`std/mem` →](mem.md)

# Module `std/math`

```ts
import { PI, sqrt, lerp, gcd, wrap, clamp, safe } from "std/math";
```

Mathematical constants, floating-point operations, trigonometry, integer number-theory helpers, and overflow-mode arithmetic intrinsics (`wrap`, `clamp`, `safe`).

---

## Constants

| Constant | Type | Description |
| --- | --- | --- |
| `PI` | `number` | $\pi \approx 3.141592653589793$ |
| `TAU` | `number` | $2\pi \approx 6.283185307179586$ |
| `E` | `number` | Euler's number $e \approx 2.718281828459045$ |
| `LN2`, `LN10` | `number` | $\ln(2)$ and $\ln(10)$ |
| `LOG2E`, `LOG10E` | `number` | $\log_2(e)$ and $\log_{10}(e)$ |
| `SQRT2`, `SQRT1_2` | `number` | $\sqrt{2}$ and $1/\sqrt{2}$ |
| `EPSILON` | `number` | IEEE 754 `f64` machine epsilon ($2^{-52}$) |
| `INFINITY`, `NEG_INFINITY`, `NAN` | `number` | IEEE 754 special values |

---

## Floating-Point Functions

| Signature | Description |
| --- | --- |
| `abs(x: number): number` | Absolute value. |
| `min(a: number, b: number): number` | Minimum of two numbers. |
| `max(a: number, b: number): number` | Maximum of two numbers. |
| `floor(x: number): number` | Largest integer $\le x$. |
| `ceil(x: number): number` | Smallest integer $\ge x$. |
| `round(x: number): number` | Nearest integer. |
| `trunc(x: number): number` | Integer part toward zero. |
| `fract(x: number): number` | Fractional part `x - trunc(x)`. |
| `sign(x: number): number` | `-1`, `0`, or `1`. |
| `sqrt(x: number): number` | Square root. |
| `cbrt(x: number): number` | Cube root. |
| `pow(base: number, exp: number): number` | Exponentiation `base ** exp`. |
| `exp(x: number): number`, `exp2(x: number): number`, `expm1(x: number): number` | $e^x$, $2^x$, and $e^x - 1$. |
| `log(x: number): number`, `log2(x: number): number`, `log10(x: number): number`, `log1p(x: number): number` | $\ln(x)$, $\log_2(x)$, $\log_{10}(x)$, and $\ln(1 + x)$. |
| `mulAdd(a: number, b: number, c: number): number` | Fused multiply-add `a * b + c`. |
| `copysign(magnitude: number, sign: number): number` | Value with magnitude of `magnitude` and sign of `sign`. |
| `clampValue(x: number, lo: number, hi: number): number` | Clamps `x` into `[lo, hi]`. |
| `lerp(a: number, b: number, t: number): number` | Linear interpolation `a + (b - a) * t`. |
| `inverseLerp(a: number, b: number, value: number): number` | Normalized position of `value` in `[a, b]`. |
| `smoothstep(edge0: number, edge1: number, x: number): number` | Smooth Hermite interpolation between `edge0` and `edge1`. |
| `isNaN(x: number): boolean`, `isFinite(x: number): boolean`, `isInfinite(x: number): boolean` | IEEE 754 classification predicates. |

---

## Trigonometry

`sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y, x)`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot(x, y)`, `degToRad(degrees)`, `radToDeg(radians)`.

---

## Integer Helpers

| Signature | Description |
| --- | --- |
| `gcd(a: u64, b: u64): u64` | Greatest common divisor. |
| `lcm(a: u64, b: u64): u64` | Least common multiple. |
| `isPowerOfTwo(n: u64): boolean` | Returns `true` if `n` is a non-zero power of two. |
| `nextPowerOfTwo(n: u64): u64` | Smallest power of two $\ge n$. |

---

## Integer Overflow Intrinsics

Standard integer arithmetic stops on overflow. Use these compiler namespaces when explicit wrapping, saturating, or checked overflow behavior is desired:

- `wrap.add(a, b)`, `wrap.sub(a, b)`, `wrap.mul(a, b)` — two's-complement wrapping arithmetic.
- `clamp.add(a, b)`, `clamp.sub(a, b)`, `clamp.mul(a, b)` — saturating arithmetic clamped to `[MIN, MAX]`.
- `safe.add(a, b)`, `safe.sub(a, b)`, `safe.mul(a, b)` — checked arithmetic returning `T?` (`null` on overflow).

```ts
import { wrap, clamp, safe, gcd } from "std/math";

function main(): void {
  const a: u8 = 250;
  const b: u8 = 10;
  const wrapped: u8 = wrap.add(a, b);
  const saturated: u8 = clamp.add(a, b);
  const checked: u8? = safe.add(a, b);
  const divisor = gcd(48, 18);

  console.log(`${wrapped} ${saturated} ${checked === null} ${divisor}`);
}
```

---

## See Also

- [Types: Numbers](../types.md#numbers)
- [Low-Level Programming: Integer Arithmetic](../low-level.md#integer-arithmetic)
