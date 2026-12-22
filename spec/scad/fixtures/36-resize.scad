// SPDX-License-Identifier: MPL-2.0
// Fixture: resize.
// Exercises: a new size, a zero left as it is, auto for every axis, auto for some.
// Phase: S1
resize([30, 60, 10]) sphere(r = 10, $fn = 16);
translate([40, 0, 0]) resize([2, 2, 0]) cube();
translate([50, 0, 0]) resize([7, 0, 0], auto = true) cube([1, 2, 0.5]);
translate([60, 0, 0]) resize([10, 0, 0], auto = [true, true, false]) cube([5, 4, 1]);
