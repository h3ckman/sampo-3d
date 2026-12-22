// SPDX-License-Identifier: MPL-2.0
// Fixture: cylinder in every form.
// Exercises: h and r, d, r1 and r2, d1 and d2, a cone to a point, center, the larger radius
//   setting the fragments, the positional order (h, r1, r2).
// Phase: S1
cylinder(h = 10, r = 3);
translate([10, 0, 0]) cylinder(h = 10, d = 6, $fn = 7);
translate([20, 0, 0]) cylinder(h = 10, r1 = 4, r2 = 1);
translate([30, 0, 0]) cylinder(h = 10, d1 = 8, d2 = 0);
translate([40, 0, 0]) cylinder(h = 10, r = 3, center = true);
translate([50, 0, 0]) cylinder(10, 4, 2);
translate([60, 0, 0]) cylinder(h = 5, r1 = 0.5, r2 = 15);
