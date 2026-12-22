// SPDX-License-Identifier: MPL-2.0
// Fixture: 2D and 3D at the same top level, and in one union. The manual doesn't say what
//   happens: the oracle's result and warnings pin it down.
// Exercises: a square beside a cube, a union of a circle and a sphere.
// Phase: S1
cube(5);
translate([10, 0, 0]) square(5);
translate([20, 0, 0]) union() { sphere(2); circle(4); }
