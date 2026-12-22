// SPDX-License-Identifier: MPL-2.0
// Fixture: recursion.
// Exercises: plain recursion, tail calls in ?: deep enough to need them, recursive modules.
// Phase: S1
function fact(n) = n <= 1 ? 1 : n * fact(n - 1);
function sum_to(n, acc = 0) = n == 0 ? acc : sum_to(n - 1, acc + n);
function fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2);
echo(fact10 = fact(10), fib15 = fib(15));
echo(tail_100000 = sum_to(100000));
module tower(n) {
    cube([n, n, 1], center = true);
    if (n > 1) translate([0, 0, 1]) tower(n - 1);
}
tower(6);
