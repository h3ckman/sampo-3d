// SPDX-License-Identifier: MPL-2.0
// Fixture: assignment in a scope.
// Exercises: the last assignment wins and takes the first one's place, with a warning; reading a
//   name before its assignment.
// Phase: S1
// Oracle: echo
a = 1;
echo(a_first = a);
b = a + 10;
a = 2;
echo(a_last = a, b = b);
echo(c_before = c);
c = 5;
