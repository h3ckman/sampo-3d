// SPDX-License-Identifier: MPL-2.0
// Fixture: $fn, $fa and $fs.
// Exercises: $fn wins; $fn below 3; the $fa/$fs formula with its minimum of 5; $fa and $fs set
//   globally and per call; a cone using its larger radius; values below the minimum (a warning).
// Phase: S1
$fa = 6;
$fs = 1;
linear_extrude(height = 1) {
    circle(10);
    translate([25, 0]) circle(10, $fn = 2);
    translate([50, 0]) circle(0.5);
    translate([75, 0]) circle(10, $fa = 30, $fs = 0.1);
    translate([100, 0]) circle(10, $fs = 5);
    translate([125, 0]) circle(10, $fa = 0.001);
}
translate([0, 30, 0]) cylinder(h = 5, r1 = 1, r2 = 10);
