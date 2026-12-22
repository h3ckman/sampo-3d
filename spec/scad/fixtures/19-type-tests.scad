// SPDX-License-Identifier: MPL-2.0
// Fixture: type tests.
// Exercises: is_undef is_bool is_num is_string is_list is_function on every kind of value.
// Phase: S1
// Oracle: echo
values = [undef, true, 1, 0 / 0, 1 / 0, "s", [1], function(x) x];
echo(is_undef = [for (v = values) is_undef(v)]);
echo(is_bool = [for (v = values) is_bool(v)]);
echo(is_num = [for (v = values) is_num(v)]);
echo(is_string = [for (v = values) is_string(v)]);
echo(is_list = [for (v = values) is_list(v)]);
echo(is_function = [for (v = values) is_function(v)]);
echo(range_is_list = is_list([0:3]));
