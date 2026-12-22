// SPDX-License-Identifier: MPL-2.0
// Fixture: the ! modifier: only its subtree is rendered.
// Exercises: ! inside a translate, with other top-level objects around it.
// Phase: S1
cube(5);
translate([10, 0, 0]) !cube(3);
translate([20, 0, 0]) sphere(2);
