// SPDX-License-Identifier: MPL-2.0
// Numbers probe: asin, acos, atan and atan2, which return degrees, at special values; and PI.
// Shows how radians become degrees (exactly 90 for asin(1)?) and the signs of zero results.
// Phase: S0
// Oracle: echo
include <_exact.scad>

xs = [-1, -sqrt(3) / 2, -sqrt(2) / 2, -0.5, -0, 0, 0.5, sqrt(2) / 2, sqrt(3) / 2, 1, 1.5, 1 / 0, 0 / 0];
for (x = xs) {
    echo(x = x, asin = asin(x), acos = acos(x), atan = atan(x));
    echo(x = x, asin_bits = exact(asin(x)), acos_bits = exact(acos(x)), atan_bits = exact(atan(x)));
}
pairs = [[0, 0], [-0, 0], [0, -0], [-0, -0], [0, -1], [-0, -1], [1, 0], [-1, 0], [1, 1], [1, -1],
         [-1, -1], [-1, 1], [1, sqrt(3)], [sqrt(3), 1], [1 / 0, 1 / 0], [-1 / 0, -1 / 0], [1, 1 / 0],
         [1e-300, 1e300]];
for (p = pairs) echo(y = p[0], x = p[1], atan2 = atan2(p[0], p[1]), bits = exact(atan2(p[0], p[1])));
echo(pi = PI, pi_bits = exact(PI), two_pi_bits = exact(2 * PI), half_pi_bits = exact(PI / 2));
echo(one_radian_in_degrees_bits = exact(180 / PI), sin_one_radian_bits = exact(sin(180 / PI)));
echo(acos_minus_one_is_180 = acos(-1) == 180, asin_one_is_90 = asin(1) == 90, atan_one_is_45 = atan(1) == 45);
echo(round_trip = [for (a = [1, 10, 30, 45, 60, 89]) asin(sin(a)) - a]);
