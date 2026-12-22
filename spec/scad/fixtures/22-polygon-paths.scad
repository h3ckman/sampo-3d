// SPDX-License-Identifier: MPL-2.0
// Fixture: polygon, measured through a 1 mm extrusion.
// Exercises: points only, points with paths, a hole given as a second path, a path wound the other
//   way, a concave outline.
// Phase: S1
linear_extrude(height = 1) {
    polygon([[0, 0], [10, 0], [10, 10], [5, 4], [0, 10]]);
    translate([20, 0])
        polygon(points = [[0, 0], [10, 0], [10, 10], [0, 10], [3, 3], [7, 3], [7, 7], [3, 7]],
                paths = [[0, 1, 2, 3], [4, 5, 6, 7]]);
    translate([40, 0])
        polygon(points = [[0, 0], [10, 0], [10, 10], [0, 10], [3, 3], [3, 7], [7, 7], [7, 3]],
                paths = [[0, 1, 2, 3], [4, 5, 6, 7]]);
}
