// SPDX-License-Identifier: MPL-2.0
// Fixture: literals and operators.
// Exercises: numbers, strings, booleans, undef; + - * / % ^, unary minus, comparisons, && || !, ?:
// Phase: S1
// Oracle: echo
echo(int = 42, neg = -7, frac = 0.5, exp_lit = 1e3, small_lit = 2.5e-3);
echo(str_lit = "a \"quoted\" word\tand a tab", bool_t = true, bool_f = false, nothing = undef);
echo(add = 1 + 2, sub = 5 - 8, mul = 6 * 7, div = 7 / 2, mod = 7 % 3, neg_mod = -7 % 3);
echo(pow_op = 2 ^ 10, pow_frac = 9 ^ 0.5, right_assoc = 2 ^ 3 ^ 2, neg_pow = -2 ^ 2);
echo(precedence = 1 + 2 * 3 - 4 / 2, parens = (1 + 2) * 3);
echo(lt = 1 < 2, le = 2 <= 2, gt = 1 > 2, ge = 3 >= 4, eq = 1 == 1.0, ne = "a" != "b");
echo(and_op = true && false, or_op = true || false, not_op = !true, short = false && undef);
echo(ternary = 1 < 2 ? "yes" : "no", nested = 0 ? "a" : 1 ? "b" : "c");
echo(div_zero = 1 / 0, neg_div_zero = -1 / 0, zero_zero = 0 / 0);
echo(str_cmp = "abc" < "abd", vec_eq = [1, 2] == [1, 2], mixed_eq = 1 == "1");
