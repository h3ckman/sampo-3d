// SPDX-License-Identifier: MPL-2.0
// Used by 12-include-use.scad: only its functions and modules come in, and its top-level
// assignments run again on every call into it. Its own top-level geometry and echo don't run.
used_scale = 2;
echo("top level of use-me runs");
function used_double(x) = x * used_scale;
module used_block() { cube(used_scale); }
sphere(100);
