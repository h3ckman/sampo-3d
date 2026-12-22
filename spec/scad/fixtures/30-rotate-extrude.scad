// SPDX-License-Identifier: MPL-2.0
// Fixture: rotate_extrude.
// Exercises: a full turn (which starts at 180 degrees), angle (which starts at +X), negative
//   angle, $fn, a profile touching the axis.
// Phase: S1
rotate_extrude($fn = 24) translate([10, 0]) circle(2, $fn = 12);
translate([40, 0, 0]) rotate_extrude(angle = 90, $fn = 24) translate([10, 0]) square([2, 4]);
translate([80, 0, 0]) rotate_extrude(angle = -135, $fn = 16) translate([5, 0]) square([3, 3]);
translate([0, 40, 0]) rotate_extrude($fn = 7) polygon([[0, 0], [6, 0], [3, 8], [0, 8]]);
translate([40, 40, 0]) rotate_extrude() translate([8, 0]) square([1, 5]);
