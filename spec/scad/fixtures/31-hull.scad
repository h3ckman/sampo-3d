// SPDX-License-Identifier: MPL-2.0
// Fixture: hull, in 3D and in 2D.
// Exercises: one hull of all the children, a hull over a for, a 2D hull extruded.
// Phase: S1
hull() {
    cube(2);
    translate([10, 0, 0]) sphere(2, $fn = 12);
    translate([0, 8, 4]) cylinder(h = 1, r = 1, $fn = 8);
}
translate([30, 0, 0]) hull() for (p = [[0, 0, 0], [10, 0, 0], [5, 9, 0], [5, 3, 8]]) translate(p) sphere(1, $fn = 8);
translate([60, 0, 0]) linear_extrude(height = 1) hull() {
    circle(3, $fn = 16);
    translate([12, 4]) square(2);
}
