// SPDX-License-Identifier: MPL-2.0
// Fixture: sphere. The manual doesn't say how a sphere's rings are placed: this file's volumes
//   and bounds pin it down.
// Exercises: r and d, $fn of 3 to 12 and 30, the default fragments for small and large radii.
// Phase: S1
for (i = [0:9]) translate([i * 25, 0, 0]) sphere(r = 10, $fn = [3, 4, 5, 6, 7, 8, 9, 10, 12, 30][i]);
translate([0, 30, 0]) sphere(d = 4);
translate([40, 30, 0]) sphere(r = 20);
translate([90, 30, 0]) sphere(1);
