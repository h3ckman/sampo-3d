// SPDX-License-Identifier: MPL-2.0
// Fixture: $preview, false in a final render.
// Exercises: $preview chooses the geometry and the fragments.
// Phase: S1
echo(preview = $preview);
$fn = $preview ? 8 : 40;
if ($preview) cube(1); else cylinder(h = 5, r = 5);
