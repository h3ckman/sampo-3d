// SPDX-License-Identifier: MPL-2.0
// Numbers probe: rands with a seed. The values and their bits name the generator if anything
// does; the counts show how value_count is read; the second call shows whether a seed sticks.
// Phase: S0
// Oracle: echo
include <_exact.scad>

seeded = rands(0, 1, 5, 42);
echo(seeded = seeded, bits = [for (v = seeded) exact(v)]);
echo(same_seed_again = rands(0, 1, 5, 42) == seeded);
echo(after_seed_unseeded_count = len(rands(0, 1, 3)));
echo(seed_0 = [for (v = rands(0, 1, 4, 0)) exact(v)]);
echo(seed_1 = [for (v = rands(0, 1, 4, 1)) exact(v)]);
echo(seed_frac = [for (v = rands(0, 1, 2, 1.5)) exact(v)], seed_neg = [for (v = rands(0, 1, 2, -7)) exact(v)]);
echo(range_10_20 = rands(10, 20, 4, 7), bits = [for (v = rands(10, 20, 4, 7)) exact(v)]);
echo(reversed_bounds = rands(5, 1, 3, 3), equal_bounds = rands(5, 5, 3, 3));
echo(counts = [len(rands(0, 1, 0, 1)), len(rands(0, 1, 2.7, 1)), len(rands(0, 1, -1, 1))]);
echo(large_seed = [for (v = rands(0, 1, 2, 4294967297)) exact(v)]);
two_draws = rands(0, 1, 1, 99);
echo(sticky_first = exact(two_draws[0]), sticky_next = exact(rands(0, 1, 1)[0]));
