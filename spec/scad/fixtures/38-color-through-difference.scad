// SPDX-License-Identifier: MPL-2.0
// Fixture: color, and colors through a difference.
// Exercises: names, #rgb, #rrggbb, #rrggbbaa, alpha, vectors; a colored cutter whose cut faces
//   take the cutter's color (marble-run's cutaway). The STL loses colors; the 3MF run keeps them.
// Phase: S1
color("red") cube(5);
translate([10, 0, 0]) color("#0f0") cube(5);
translate([20, 0, 0]) color("#3366cc") cube(5);
translate([30, 0, 0]) color("#ff000080") cube(5);
translate([40, 0, 0]) color([0.2, 0.4, 0.6], alpha = 0.5) cube(5);
translate([50, 0, 0]) color("DarkSlateGray") cube(5);
translate([0, 20, 0]) color("#c08040") difference() {
    cube(10);
    color("#4080c0") translate([5, -1, 5]) cube(12);
}
