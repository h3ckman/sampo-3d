// SPDX-License-Identifier: MPL-2.0
// Fixture: function literals.
// Exercises: function values, lexical capture, functions passed and returned, stored in lists.
// Phase: S1
// Oracle: echo
k = 10;
add_k = function(x) x + k;
make_adder = function(n) function(x) x + n;
apply = function(f, v) f(v);
ops = [function(x) x + 1, function(x) x * 2];
add_5 = make_adder(5);
echo(add_k = add_k(1), adder = add_5(1), apply = apply(add_k, 2));
echo(ops = [for (f = ops) f(10)], is_fn = is_function(add_k));
echo(printed = add_k);
