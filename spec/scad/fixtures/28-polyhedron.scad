// SPDX-License-Identifier: MPL-2.0
// Fixture: polyhedron.
// Exercises: faces given clockwise seen from outside, quads, a face of more than four points, a
//   repeated point, and a solid wound the wrong way round.
// Phase: S1
points = [[0, 0, 0], [10, 0, 0], [10, 7, 0], [0, 7, 0], [0, 0, 5], [10, 0, 5], [10, 7, 5], [0, 7, 5]];
faces = [[0, 1, 2, 3], [4, 5, 1, 0], [7, 6, 5, 4], [5, 6, 2, 1], [6, 7, 3, 2], [7, 4, 0, 3]];
polyhedron(points, faces);
translate([20, 0, 0])
    polyhedron(points = [[0, 0, 0], [10, 0, 0], [5, 8, 0], [5, 3, 8]],
               faces = [[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]]);
translate([40, 0, 0])
    polyhedron(points = [[0, 0, 0], [10, 0, 0], [5, 8, 0], [5, 3, 8]],
               faces = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]);
hexagon = [for (a = [0:60:300]) [5 * cos(a), 5 * sin(a), 0]];
translate([60, 0, 0])
    polyhedron(points = concat(hexagon, [[0, 0, 6]]),
               faces = concat([[5, 4, 3, 2, 1, 0]], [for (i = [0:5]) [i, (i + 1) % 6, 6]]));
