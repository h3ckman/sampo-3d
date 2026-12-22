// SPDX-License-Identifier: MPL-2.0
// Fixture: render.
// Exercises: render() as a hint that changes nothing, with and without convexity.
// Phase: S1
render() difference() { cube(10); sphere(6, $fn = 16); }
translate([20, 0, 0]) render(convexity = 4) cube(5);
