// SPDX-License-Identifier: MPL-2.0
// Fixture: linear_extrude.
// Exercises: height, center, twist (left-handed), slices, scale as a number and a vector, scale to
//   a point.
// Phase: S1
linear_extrude(height = 10) square(5);
translate([10, 0, 0]) linear_extrude(height = 10, center = true) square(5);
translate([20, 0, 0]) linear_extrude(height = 20, twist = 90, slices = 10) square(5, center = true);
translate([30, 0, 0]) linear_extrude(height = 20, twist = -180) translate([2, 0]) square(3);
translate([40, 0, 0]) linear_extrude(height = 10, scale = 0.5) circle(4, $fn = 12);
translate([50, 0, 0]) linear_extrude(height = 10, scale = [1.5, 0.5]) square(4, center = true);
translate([60, 0, 0]) linear_extrude(height = 10, scale = 0) square(4, center = true);
