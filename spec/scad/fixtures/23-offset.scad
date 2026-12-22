// SPDX-License-Identifier: MPL-2.0
// Fixture: offset, measured through a 1 mm extrusion.
// Exercises: r out and in (round joins and their fragments), delta out and in, chamfer, the
//   unnamed argument as r.
// Phase: S1
module l_shape() { polygon([[0, 0], [10, 0], [10, 4], [4, 4], [4, 10], [0, 10]]); }
linear_extrude(height = 1) {
    offset(r = 2) l_shape();
    translate([20, 0]) offset(r = -1) l_shape();
    translate([40, 0]) offset(delta = 2) l_shape();
    translate([60, 0]) offset(delta = 2, chamfer = true) l_shape();
    translate([80, 0]) offset(delta = -1) l_shape();
    translate([100, 0]) offset(1.5, $fn = 8) l_shape();
}
