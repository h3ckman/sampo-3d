// SPDX-License-Identifier: MPL-2.0
// Fixture: multmatrix.
// Exercises: a 3x4 matrix, a 4x4 matrix whose last row is ignored, shears, a rotation by matrix.
// Phase: S1
multmatrix([[1, 0, 0, 5], [0, 1, 0, 0], [0, 0, 1, 0]]) cube(2);
translate([10, 0, 0]) multmatrix([[1, 0.5, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0.3, 0.3, 0.3, 2]]) cube(4);
translate([20, 0, 0]) multmatrix([[1, 0, 0, 0], [0, 1, 0.7, 0], [0, 0, 1, 0]]) cube(4);
a = 30;
translate([40, 0, 0]) multmatrix([[cos(a), -sin(a), 0, 0], [sin(a), cos(a), 0, 0], [0, 0, 1, 0]]) cube([8, 2, 2]);
