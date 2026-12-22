// SPDX-License-Identifier: MPL-2.0
// Fixture: scopes.
// Exercises: a bare {} is not a scope; if and each for pass have their own; nothing leaks out;
//   local functions and modules inside a module.
// Phase: S1
// Oracle: echo
x = 1;
{
    x_in_braces = 2;
}
echo(x_in_braces = x_in_braces);
if (true) {
    y = 3;
    echo(y_inside_if = y);
}
echo(y_after_if = y);
for (i = [1:3]) {
    z = i * 10;
    echo(i = i, z = z);
}
echo(z_after_for = z);
module outer() {
    function twice(v) = 2 * v;
    module say(v) { echo(inner = v); }
    say(twice(x));
}
outer();
