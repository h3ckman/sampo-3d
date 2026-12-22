// SPDX-License-Identifier: MPL-2.0
// Numbers probe: how echo and str print numbers (the manual says five significant digits, and its
// examples print six), and other values.
// Phase: S0
// Oracle: echo
numbers = [0, -0, 1, -1, 7, 10, 100000, 999999, 1000000, 1000002, 1234567, 123456789,
           9007199254740992, 1e15, 1e16, 1e17, 1e21, 1e22, 1e100, 1e308, 1.7976931348623157e308,
           0.1, 0.5, 0.25, 0.125, 1 / 3, 2 / 3, 0.1 + 0.2, 1e-4, 1e-5, 1.5e-5, 0.000012345,
           0.0001234565, 1e-300, 2.2250738585072014e-308, 5e-324, 3.14159265358979,
           123456.5, 1234565, 12345.65, 0.999999, 0.9999995, 9.999995, 99999.95, 2.5, -2.5,
           1 / 0, -1 / 0, 0 / 0, -(0 / 0)];
for (n = numbers) echo(n, str(n), [n]);
echo(named = 1 / 3, list = [1, -0, 0.5, [2, [3]]], empty = []);
echo(range = [0:1:10], range_frac = [0:0.1:1], range_neg = [5:-1:0], range_two = [0:3]);
echo(bools = [true, false], undef_value = undef, string = "tab\there \"quoted\" back\\slash");
echo(str_mix = str("n=", 1e6, " m=", -0, " f=", 1 / 3, " v=", [1, 2]));
echo(function_value = function(x) x * 2);
echo("unnamed", 1.0, 2.50, -0.0);
