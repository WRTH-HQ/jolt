# Module `std/math`

Extended math namespaces (`Float`, `Int`), arbitrary-precision integers (`BigInt`), and explicit overflow-mode integer arithmetic (`wrap`, `clamp`, `safe`). No dependency permission required.

Everyday floating-point operations (`Math.PI`, `Math.floor`, `Math.sqrt`, `Math.sin`, `Math.min`, `Math.max`, and related functions) are already available through the global `Math` prelude with no import needed; see [Types & Collections](../types.md#parsing-formatting-number-and-math). Import `std/math` when you need the additional `Float` or `Int` helpers, `BigInt`, or checked/wrapping/saturating integer arithmetic.

## Import

```ts
import {
  BigInt,
  BigIntDivRem,
  BigIntError,
  Float,
  Int,
  clamp,
  safe,
  wrap,
} from "std/math";
```

## `Float` namespace

- **Constants (`number` / `f64`):** `Float.PI`, `Float.TAU`, `Float.E`, `Float.LN2`, `Float.LN10`, `Float.LOG2E`, `Float.LOG10E`, `Float.SQRT2`, `Float.SQRT1_2`, `Float.EPSILON`, `Float.INFINITY`, `Float.NEG_INFINITY`, `Float.NAN`.
- **General math:** `abs`, `min`, `max`, `floor`, `ceil`, `round`, `trunc`, `fract`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `exp2`, `expm1`, `log`, `log2`, `log10`, `log1p`, `mulAdd(a, b, c)` (fused multiply-add), `copysign(magnitude, sign)`, `clamp(x, lo, hi)`, `lerp(a, b, t)`, `inverseLerp(a, b, value)`, `smoothstep(edge0, edge1, x)`.
- **Classification (`boolean`):** `Float.isNaN(x)`, `Float.isFinite(x)`, `Float.isInfinite(x)`.
- **Trigonometry & hyperbolic (radians):** `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y, x)`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh`, `hypot(x, y)`, `degToRad(deg)`, `radToDeg(rad)`.

## `Int` namespace

| Signature | Description |
| --- | --- |
| `Int.gcd(a: u64, b: u64): u64` | Greatest common divisor |
| `Int.lcm(a: u64, b: u64): u64` | Least common multiple |
| `Int.isPowerOfTwo(n: u64): boolean` | `true` if `n` is a non-zero power of two |
| `Int.nextPowerOfTwo(n: u64): u64` | Smallest power of two `>= n` |

## Arbitrary-precision integers (`BigInt`)

Signed arbitrary-precision integers backed by base-2^32 limbs, with `BigIntError` (implements `Error`) and `BigIntDivRem` (`{ quotient: BigInt; remainder: BigInt }`).

| Category | Members |
| --- | --- |
| Construction | `new BigInt(value?)`, `BigInt.zero()`, `BigInt.one()`, `BigInt.from(n)` (up to `i128`), `BigInt.fromUnsigned(n)` (up to `u128`), `BigInt.fromNumber(n)`, `BigInt.parse(text, radix?)` (auto-detects `0x`/`0b`/`0o`/decimal, supports `_`, radices 2 to 36), `BigInt.fromBytes(bytes, negative?)` (big-endian), `BigInt.fromBytesLe(bytes, negative?)` (little-endian) |
| Arithmetic | `add`, `sub`, `mul`, `divRem`, `div`, `rem`, `neg`, `abs`, `pow(exp)`, `modPow(exp, modulus)`, `gcd`, `sqrt` |
| Bitwise | Two's-complement `and`, `or`, `xor`, `not`, `shl`, `shr`, `bitLength`, `bit(index)` |
| Comparison | `compare`, `equals`, `lt`, `lte`, `gt`, `gte`, `isZero`, `isNegative`, `isPositive`, `isEven`, `isOdd`, `sign` |
| Conversion | `toString()`, `toRadix(radix)` (2 to 36), `toI64()`, `toU64()`, `toI128()`, `toU128()`, `toNumber()`, `toBytes()`, `toBytesLe()` |

## Overflow-mode arithmetic (`wrap`, `clamp`, `safe`)

Works on all sized integer types (available in freestanding `"runtime": "none"` builds):

| Namespace | Operations | Behavior |
| --- | --- | --- |
| `wrap` | `wrap.add(a, b)`, `wrap.sub(a, b)`, `wrap.mul(a, b)` | Two's-complement wrap modulo 2^bits in all build modes |
| `clamp` | `clamp.add(a, b)`, `clamp.sub(a, b)`, `clamp.mul(a, b)` | Saturates at type minimum/maximum |
| `safe` | `safe.add(a, b)`, `safe.sub(a, b)`, `safe.mul(a, b)`, `safe.div(a, b)`, `safe.rem(a, b)` | Returns `T?` (`null` on overflow, zero divisor, or signed `MIN / -1`) |

For ordinary integer division `.div(b)` and remainder `%`, see [Syntax & Operators](../syntax.md) and [Types & Collections](../types.md).

## Example

```ts
import { BigInt, Float, Int, clamp, safe, wrap } from "std/math";

function main(): void {
  const a: u8 = 250;
  const b: u8 = 10;
  const wrapped: u8 = wrap.add(a, b);
  const saturated: u8 = clamp.add(a, b);
  const checked: u8? = safe.add(a, b);
  const divisor = Int.gcd(48, 18);
  const mid = Float.lerp(0.0, Float.PI, 0.5);

  const m127 = BigInt.one().shl(127).sub(BigInt.one());
  const r = BigInt.from(3).modPow(m127.sub(BigInt.one()), m127);
  console.log(`${wrapped} ${saturated} ${checked === null} ${divisor} ${mid} ${r.ok}`);
}
```
