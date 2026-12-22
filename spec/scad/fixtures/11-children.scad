// SPDX-License-Identifier: MPL-2.0
// Fixture: children().
// Exercises: children() all, by index, by range and by vector; $children, counting a sub-scope
//   and an echo as children.
// Phase: S1
module row(gap = 12) {
    echo(children = $children);
    for (i = [0:$children - 1]) translate([i * gap, 0, 0]) children(i);
}
module first_and_last() {
    children(0);
    translate([0, 20, 0]) children([$children - 1]);
    translate([0, 40, 0]) children([0:1]);
}
row() {
    cube(5);
    sphere(3);
    { cylinder(h = 5, r = 2); translate([0, 0, 5]) cylinder(h = 2, r = 3); }
    cylinder(h = 6, r1 = 3, r2 = 0);
}
translate([0, 30, 0]) first_and_last() {
    cube(4);
    echo("an echo is a child");
    sphere(2);
}
