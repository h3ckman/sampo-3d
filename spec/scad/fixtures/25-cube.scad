// SPDX-License-Identifier: MPL-2.0
// Fixture: cube.
// Exercises: a number, a vector, center, a zero size.
// Phase: S1
cube(5);
translate([10, 0, 0]) cube([2, 3, 4]);
translate([20, 0, 0]) cube([4, 4, 4], center = true);
translate([30, 0, 0]) cube([0, 2, 2]);
