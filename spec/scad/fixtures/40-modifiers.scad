// SPDX-License-Identifier: MPL-2.0
// Fixture: the modifiers in a final render.
// Exercises: * drops its subtree; # and % keep or drop theirs in a render (% is background and
//   leaves the result); ! is tested alone in 40b.
// Phase: S1
cube(5);
*translate([10, 0, 0]) cube(5);
#translate([20, 0, 0]) cube(5);
%translate([30, 0, 0]) cube(5);
