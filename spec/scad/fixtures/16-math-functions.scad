// SPDX-License-Identifier: MPL-2.0
// Fixture: the math built-ins, at ordinary values (the edge values are in spec/scad/probe/).
// Exercises: abs sign sin cos tan acos asin atan atan2 floor round ceil ln log pow sqrt exp min max
//   norm cross, PI.
// Phase: S1
// Oracle: echo
echo(abs = abs(-2.5), sign = [sign(-3), sign(0), sign(2)]);
echo(sin = sin(30), cos = cos(60), tan = tan(45), asin = asin(0.5), acos = acos(0.5));
echo(atan = atan(1), atan2 = atan2(1, -1));
echo(floor = floor(-1.5), round = [round(2.5), round(-2.5), round(0.49)], ceil = ceil(-1.5));
echo(ln = ln(10), log = log(1000), log2 = log(2, 8), pow = pow(2, 0.5), sqrt = sqrt(2));
echo(exp = exp(1), min = min(3, 1, 2), max = max([4, 9, 2]), min_list = min([5, 3]));
echo(norm = norm([3, 4]), cross = cross([1, 0, 0], [0, 1, 0]), pi = PI);
