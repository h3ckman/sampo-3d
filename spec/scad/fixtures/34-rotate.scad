// SPDX-License-Identifier: MPL-2.0
// Fixture: rotate.
// Exercises: a scalar (about Z), a vector (X, then Y, then Z), an angle about an axis, multiples
//   of 90 degrees that must stay exact.
// Phase: S1
rotate(30) cube([10, 2, 2]);
translate([20, 0, 0]) rotate([90, 0, 0]) cube([10, 2, 2]);
translate([40, 0, 0]) rotate([30, 45, 60]) cube([10, 2, 2]);
translate([60, 0, 0]) rotate(a = 45, v = [1, 1, 0]) cube([10, 2, 2]);
translate([80, 0, 0]) rotate([0, 0, 270]) rotate([180, 0, 0]) cube([10, 2, 2]);
translate([100, 0, 0]) rotate(-720 + 90) cube([10, 2, 2]);
