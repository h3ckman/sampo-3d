// SPDX-License-Identifier: MPL-2.0
// Fixture: undef, truth, vectors and indexing.
// Exercises: undef in arithmetic and comparisons, what is true, vector arithmetic of unequal
//   lengths, dot and matrix products, .x .y .z, out-of-range and negative indices.
// Phase: S1
// Oracle: echo
echo(undef_plus = undef + 1, undef_eq = undef == undef, undef_lt = undef < 1);
echo(truthy = [for (v = [0, -0, 1, "", "a", [], [false], undef, 0 / 0, true, false]) v ? 1 : 0]);
a = [1, 2, 3];
b = [10, 20];
echo(sum = a + b, diff = a - b, scaled = a * 2, negated = -a, divided = a / 2);
echo(dot = a * [1, 1, 1], matvec = [[1, 0, 0], [0, 2, 0]] * a, bad_dot = a * b);
echo(x = a.x, y = a.y, z = a.z, idx = a[1], past = a[5], negative = a[-1], frac = a[1.7]);
echo(nested = [[1, 2], [3, 4]][1][0], str_index = "hello"[1]);
