// SPDX-License-Identifier: MPL-2.0
// Fixture: circle and square, measured through a 1 mm extrusion (volume = area).
// Exercises: circle by r and d, with $fn and the default fragments; square by number and vector,
//   centered or not. A circle is inscribed with a corner on +X.
// Phase: S1
linear_extrude(height = 1) {
    circle(r = 5);
    translate([15, 0]) circle(d = 10, $fn = 6);
    translate([30, 0]) circle(r = 0.5);
    translate([0, 15]) square(4);
    translate([15, 15]) square([6, 3], center = true);
}
