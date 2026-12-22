// SPDX-License-Identifier: MPL-2.0
// The numbers probe's helper (docs/scad/oracle.md): echo prints about six significant digits, so
// exact(x) spells out every bit of a number as small integers that echo prints exactly.
//
//   exact(x) = [sign, exponent, m1, m2, m3, m4]   for finite x other than zero, where
//              |x| = (m1 * 2^39 + m2 * 2^26 + m3 * 2^13 + m4) * 2^(exponent - 52)
//              and m1 holds the leading bit (m1 < 2^14; m2, m3, m4 < 2^13)
//            = [sign, "zero"]                     for 0 and -0 (sign from 1 / x)
//            = ["inf", sign] or ["nan"]
//
// Halving, doubling, floor and subtracting a smaller power-of-two multiple are exact in binary
// floating point, so the integers are the number's own bits, whatever the math library.
// Files whose names start with "_" are helpers: the oracle doesn't render them alone.

function _normalize(m, e) =
    m >= 2 ? _normalize(m / 2, e + 1)
    : m < 1 ? _normalize(m * 2, e - 1)
    : [m, e];

function _chunks(big) = let(
    c1 = floor(big / 549755813888),
    r1 = big - c1 * 549755813888,
    c2 = floor(r1 / 67108864),
    r2 = r1 - c2 * 67108864,
    c3 = floor(r2 / 8192),
    c4 = r2 - c3 * 8192
) [c1, c2, c3, c4];

function exact(x) =
    x != x ? ["nan"]
    : x == 1 / 0 ? ["inf", 1]
    : x == -1 / 0 ? ["inf", -1]
    : x == 0 ? [1 / x < 0 ? -1 : 1, "zero"]
    : let(sign = x < 0 ? -1 : 1, n = _normalize(abs(x), 0))
      concat([sign, n[1]], _chunks(n[0] * 4503599627370496));
