// SPDX-License-Identifier: MPL-2.0
// Fixture: if and else, as statements, on geometry.
// Exercises: if, else if, else; conditions that are numbers, strings, lists and undef.
// Phase: S1
part = "b";
if (part == "a") cube(1);
else if (part == "b") translate([2, 0, 0]) cube(2);
else sphere(1);
if (0) cube(10);
if ("") cube(10);
if ([]) cube(10);
if (undef) cube(10);
if ([0]) translate([10, 0, 0]) cube(1);
if (0 / 0) translate([0, 10, 0]) cube(1);
