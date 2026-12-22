// SPDX-License-Identifier: MPL-2.0
// Fixture: functions and modules with arguments.
// Exercises: defaults, defaults that read globals, named and positional arguments, missing and
//   extra arguments, $ variables passed as named arguments to user modules.
// Phase: S1
// Oracle: echo
size = 4;
function area(w, h = size) = w * h;
echo(positional = area(2, 3), default_global = area(2), named = area(h = 5, w = 2));
echo(missing = area(), extra = area(1, 2, 3), unknown_name = area(2, q = 9));
module show(a = 1, b = a + 1) { echo(a = a, b = b, fn = $fn); }
show();
show(5);
show(b = 7);
show($fn = 12);
function count(n) = n <= 0 ? 0 : 1 + count(n - 1);
echo(count5 = count(5));
