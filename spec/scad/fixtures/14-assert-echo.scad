// SPDX-License-Identifier: MPL-2.0
// Fixture: assert and echo.
// Exercises: echo as a statement (named, unnamed, nested lists) and as an expression (printed
//   before the value); assert as a statement and an expression that pass.
// Phase: S1
// Oracle: echo
echo("plain", 1, [1, [2, "three"]], named = true);
echo();
v = echo("in an expression") 3;
echo(v = v);
function f(n) = echo(n = n) n <= 0 ? 0 : f(n - 1);
echo(f = f(2));
assert(v == 3, "v is three");
w = assert(v > 0) v * 2;
echo(w = w);
