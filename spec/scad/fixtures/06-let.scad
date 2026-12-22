// SPDX-License-Identifier: MPL-2.0
// Fixture: let.
// Exercises: let in an expression (sequential), let as a statement, shadowing.
// Phase: S1
// Oracle: echo
a = 1;
echo(sequential = let(a = 2, b = a * 3) [a, b]);
echo(outer_a = a);
let(c = 4, d = c + 1) {
    echo(c = c, d = d);
}
function hyp(x, y) = let(sq = x * x + y * y) sqrt(sq);
echo(hyp = hyp(3, 4));
