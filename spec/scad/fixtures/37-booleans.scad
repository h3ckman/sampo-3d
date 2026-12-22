// SPDX-License-Identifier: MPL-2.0
// Fixture: union, difference and intersection.
// Exercises: each with several children, coplanar faces, a difference that leaves two pieces,
//   the implicit union at the top level.
// Phase: S1
union() { cube(10); translate([5, 5, 5]) cube(10); }
translate([30, 0, 0]) difference() {
    cube(10);
    translate([5, 5, 0]) cylinder(h = 10, r = 3, $fn = 12);
    translate([-1, -1, 8]) cube(3);
}
translate([60, 0, 0]) intersection() { cube(10, center = true); sphere(6.5, $fn = 24); cylinder(h = 20, r = 6, center = true, $fn = 24); }
translate([90, 0, 0]) difference() { cube([20, 4, 4]); translate([9, -1, -1]) cube([2, 6, 6]); }
translate([0, 30, 0]) cube(5);
translate([3, 30, 0]) cube(5);
