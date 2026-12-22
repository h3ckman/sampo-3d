// SPDX-License-Identifier: MPL-2.0
// Numbers probe: pow, ^, exp, ln, log and sqrt at edge values, with every bit of each result.
// Phase: S0
// Oracle: echo
include <_exact.scad>

module show(name, value) echo(name = name, value = value, bits = exact(value));
pow_cases = [[0, 0], [0, -1], [-0, -1], [0, 0.5], [2, 0.5], [2, 10], [2, 1024], [2, -1074],
             [2, -1075], [-2, 2], [-2, 3], [-2, 0.5], [-8, 1 / 3], [10, -1], [10, 22], [10, 23],
             [1.0000001, 1e7], [1 / 0, 0], [0 / 0, 0], [1, 0 / 0], [-1, 1 / 0], [0.5, -1 / 0]];
for (c = pow_cases) {
    show(str("pow(", c[0], ", ", c[1], ")"), pow(c[0], c[1]));
    show(str(c[0], " ^ ", c[1]), c[0] ^ c[1]);
}
for (x = [0, -0, 1, -1, 0.5, 2, 709, 709.8, 710, -745, -746, 1 / 0, -1 / 0]) show(str("exp(", x, ")"), exp(x));
for (x = [0, -0, 1, -1, 2, 10, exp(1), 1e-300, 5e-324, 1 / 0]) show(str("ln(", x, ")"), ln(x));
for (x = [0, 1, 2, 10, 1000, 1e22, 1e-5, -1]) show(str("log(", x, ")"), log(x));
show("log(2, 8)", log(2, 8));
show("log(10, 1000)", log(10, 1000));
for (x = [0, -0, 1, 2, 3, 1e-310, -1, 1 / 0]) show(str("sqrt(", x, ")"), sqrt(x));
echo(e_bits = exact(exp(1)), ln2_bits = exact(ln(2)), ln10_bits = exact(ln(10)));
echo(precedence = [-2 ^ 2, (-2) ^ 2, 2 ^ -1, 2 ^ 3 ^ 2]);
echo(min_max_zero = [exact(min(0, -0)), exact(min(-0, 0)), exact(max(0, -0)), exact(max(-0, 0))]);
echo(abs_neg_zero = exact(abs(-0)), sign_neg_zero = exact(sign(-0)), round_neg_half = exact(round(-0.4)));
echo(floor_ceil_zero = [exact(floor(-0.5)), exact(ceil(-0.5)), exact(-0 + 0), exact(-0 * 1)]);
