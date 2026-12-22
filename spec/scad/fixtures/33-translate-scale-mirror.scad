// SPDX-License-Identifier: MPL-2.0
// Fixture: translate, scale and mirror.
// Exercises: translate by 2 and 3 numbers, scale by a number and a vector, a negative scale,
//   mirror through a plane at the origin, mirror by a non-unit normal.
// Phase: S1
translate([5, 0]) cube(2);
translate([10, 0, 3]) scale(2) cube(1);
translate([20, 0, 0]) scale([1, 2, 3]) cube(1);
translate([30, 0, 0]) scale([-1, 1, 1]) cube([3, 1, 1]);
mirror([1, 0, 0]) translate([5, 0, 0]) cylinder(h = 2, r1 = 2, r2 = 0, $fn = 6);
translate([0, 20, 0]) mirror([1, 1, 0]) cube([4, 1, 1]);
