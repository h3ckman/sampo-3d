// SPDX-License-Identifier: MPL-2.0
// Fixture: text in Liberation Sans, measured through a 1 mm extrusion.
// Exercises: size (roughly the capital height), halign and valign, spacing, the default font.
// Phase: S1
linear_extrude(height = 1) {
    text("Forge 42", size = 10, font = "Liberation Sans");
    translate([0, -20]) text("Ag", size = 10, font = "Liberation Sans", halign = "center", valign = "center");
    translate([0, -40]) text("wide", size = 5, font = "Liberation Sans", spacing = 1.5);
    translate([0, -60]) text("Bold", size = 8, font = "Liberation Sans:style=Bold", halign = "right");
    translate([0, -80]) text("default");
}
