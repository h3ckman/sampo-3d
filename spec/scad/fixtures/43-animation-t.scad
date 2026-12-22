// SPDX-License-Identifier: MPL-2.0
// Fixture: $t. A command-line render runs with $t = 0 unless -D sets it.
// Exercises: $t in a transform and in echo.
// Phase: S1
echo(t = $t);
rotate($t * 360) translate([10, 0, 0]) cube(2);
translate([0, 0, 10 * sin($t * 360)]) sphere(2, $fn = 12);
