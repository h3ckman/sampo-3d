// SPDX-License-Identifier: MPL-2.0
// Fixture: minkowski, in 3D and in 2D.
// Exercises: a box rounded by a cylinder and by a sphere, a non-convex child, a 2D minkowski
//   extruded; the second child's origin matters.
// Phase: S1
minkowski() {
    cube([10, 10, 1]);
    cylinder(r = 2, h = 1, $fn = 16);
}
translate([30, 0, 0]) minkowski() {
    cube([8, 8, 4], center = true);
    sphere(1, $fn = 8);
}
translate([60, 0, 0]) minkowski() {
    difference() { cube([10, 10, 3]); translate([3, 3, -1]) cube([4, 4, 5]); }
    sphere(0.5, $fn = 8);
}
translate([90, 0, 0]) linear_extrude(height = 1) minkowski() {
    polygon([[0, 0], [8, 0], [8, 2], [2, 2], [2, 8], [0, 8]]);
    circle(1, $fn = 8);
}
