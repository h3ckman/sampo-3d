// SPDX-License-Identifier: MPL-2.0
// Fixture: include and use.
// Exercises: include pastes the file in; use brings only functions and modules; a variable
//   overridden after an include acts at its original place; the library's own variables are
//   invisible through use.
// Phase: S1
include <lib/include-me.scad>
use <lib/use-me.scad>
lib_size = 4;
echo(lib_size = lib_size, used = used_double(5), hidden = used_scale);
lib_block();
translate([10, 0, 0]) used_block();
