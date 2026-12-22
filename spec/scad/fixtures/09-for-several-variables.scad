// SPDX-License-Identifier: MPL-2.0
// Fixture: for with several variables, and intersection_for.
// Exercises: two-variable for nests and unions; intersection_for intersects its passes.
// Phase: S1
for (x = [0, 20], y = [0:10:20]) translate([x, y, 0]) cube([5, 5, 2 + x / 10 + y / 10]);
translate([60, 0, 0])
    intersection_for (a = [0, 60, 120])
        rotate([0, 0, a]) cube([30, 10, 10], center = true);
