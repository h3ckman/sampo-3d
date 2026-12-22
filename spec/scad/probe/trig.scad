// SPDX-License-Identifier: MPL-2.0
// Numbers probe: sin, cos and tan, in degrees, at special and awkward angles (the plan's AD-5).
// Each line shows echo's own formatting, then every bit (see _exact.scad). The signs of zeros
// show in the bits, and in 1 / value (inf or -inf).
// Phase: S0
// Oracle: echo
include <_exact.scad>

angles = [0, -0, 15, 30, 45, 60, 75, 90, 120, 135, 150, 180, 210, 225, 240, 270, 300, 315, 330,
          360, 450, 540, 720, -15, -30, -45, -60, -90, -180, -270, -360, 1, 0.5, 1e-10, 89.999999,
          90.000001, 1e6 + 30, 1e15 + 90, 1e16, 1e20, 1e22, 1e300, -1e300, 9007199254740992,
          395824185034536960030, 0.1, 1 / 3, 179.99999999999997, 360 * 1e10 + 45];
for (a = angles) {
    echo(a = a, a_bits = exact(a), sin = sin(a), cos = cos(a), tan = tan(a));
    echo(a = a, sin_bits = exact(sin(a)), cos_bits = exact(cos(a)), tan_bits = exact(tan(a)));
    echo(a = a, one_over = [1 / sin(a), 1 / cos(a), 1 / tan(a)]);
}
