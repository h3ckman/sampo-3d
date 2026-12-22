// SPDX-License-Identifier: MPL-2.0
// Fixture: list comprehensions.
// Exercises: for, nested for, each, if, if/else, let, C-style for, else binding to the nearest if.
// Phase: S1
// Oracle: echo
echo(squares = [for (i = [1:5]) i * i]);
echo(pairs = [for (i = [0:1], j = [0:2]) [i, j]]);
echo(flat = [for (i = [1:3]) each [i, -i]]);
echo(each_range = [each [0:3]]);
echo(evens = [for (i = [0:9]) if (i % 2 == 0) i]);
echo(sign = [for (i = [-2:2]) if (i < 0) "neg" else if (i == 0) "zero" else "pos"]);
echo(dangling = [for (i = [0:3]) if (i > 0) if (i > 2) "big" else "small"]);
echo(with_let = [for (i = [1:3]) let(j = i * 10) j + i]);
echo(c_style = [for (i = 0, s = 0; i < 5; i = i + 1, s = s + i) s]);
echo(nested_lists = [for (i = [1:2]) [for (j = [1:i]) j]]);
echo(strings = [for (c = "abc") c]);
