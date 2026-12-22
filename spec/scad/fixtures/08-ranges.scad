// SPDX-License-Identifier: MPL-2.0
// Fixture: ranges.
// Exercises: inclusive ends, steps, negative steps, start > end with and without a step, ranges
//   printed by echo, ranges that aren't vectors.
// Phase: S1
// Oracle: echo
r = [0:2:10];
echo(range = r, listed = [for (i = r) i], len_of_range = len(r));
echo(down = [for (i = [5:-1:0]) i], down_wrong_way = [for (i = [0:-1:5]) i]);
echo(swapped = [for (i = [5:1]) i], swapped_step = [for (i = [5:1:1]) i]);
echo(fractional = [for (i = [0:0.25:1]) i], single = [for (i = [3:3]) i]);
echo(index_range = r[1]);
