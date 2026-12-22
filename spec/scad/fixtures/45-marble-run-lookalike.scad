// SPDX-License-Identifier: MPL-2.0
// Fixture: a marble run of our own, standing in for ScadBox's marble-run.scad (which has no
//   licence and stays out of the repo). Written from the plan's and the research's description of
//   what that file needs, never from the file itself.
// Exercises: the Customizer (tabs, sliders, dropdowns, a checkbox, hex colours, [Hidden]);
//   recursion (plain and tail calls in ?:), let, comprehensions with for and each, a
//   negative-step range, a two-variable for, hull over a for, vector maths, $fn globally and per
//   call, $t, four cylinder forms, colour on a cutter so cut faces keep the block's colour, echo
//   with names.
// Phase: S1

/* [Marble] */
// Marble diameter (mm)
marble_d = 14; // [10:1:22]
// Clearance around the marble in a channel (mm)
channel_gap = 1.5; // [0.5:0.25:3]

/* [Blocks] */
// How many blocks are stacked
blocks = 3; // [1:1:5]
// Block side (mm)
block_size = 60; // [50:5:90]
// Drop of each channel, as a share of the block's height
channel_drop = 0.3; // [0:0.025:1]

/* [Fit] */
// Peg clearance per side (mm)
peg_gap = 0.2; // [0:0.05:0.5]

/* [Parts] */
// Which parts to show
part = "all"; // [all, base, block]
// Laid out to print, or stacked
layout = "assembled"; // [print, assembled]
// Cut the blocks open to see the channels
cutaway = false;

/* [Colours] */
// First block
colour_a = "#d9653b";
// Second block
colour_b = "#3b8fd9";
// Third block
colour_c = "#5cb85c";
// Base
colour_base = "#555555";
// Catch cup
colour_cup = "#e0c050";
// Marble
colour_marble = "#f4f4f4";

/* [Hidden] */
$fn = 32;
block_h = block_size * 0.6;
peg_h = 4;
peg_dia = 8;
marble_fn = 24;
explode = layout == "print" ? 0 : 1;
colours = [colour_a, colour_b, colour_c];
channel_d = marble_d + 2 * channel_gap;

// One step per block: [entry point, exit point, height of the block's floor].
steps = [for (i = [0:blocks - 1]) let(
    turn = i % 2 == 0 ? 1 : -1,
    z = i * block_h,
    top = z + block_h - channel_d / 2 - 2,
    bottom = top - block_h * channel_drop
) [[-turn * block_size * 0.3, 0, top], [turn * block_size * 0.3, 0, bottom], z]];

// The marble's path from the top block down: every entry and exit, highest first.
run_path = [for (i = [blocks - 1:-1:0]) each [steps[i][0], steps[i][1]]];

function stretch(p, i) = norm(p[i + 1] - p[i]);
// Plain recursion: the length of the path from point i on.
function path_time(p, i = 0) = i >= len(p) - 1 ? 0 : stretch(p, i) + path_time(p, i + 1);
// A tail call inside ?: walks the path until distance d is used up.
function walk(p, d, i = 0) =
    i >= len(p) - 1 ? p[len(p) - 1]
    : d <= stretch(p, i) ? p[i] + (p[i + 1] - p[i]) * (d / stretch(p, i))
    : walk(p, d - stretch(p, i), i + 1);
// Down the run for the first 80% of the cycle, then eased back up.
function marble_at(t) = let(total = path_time(run_path), back = (1 - cos((t - 0.8) / 0.2 * 180)) / 2)
    t < 0.8 ? walk(run_path, total * t / 0.8) : walk(run_path, total * (1 - back));

module pegs(h = peg_h, d = peg_dia) {
    for (x = [-1, 1], y = [-1, 1])
        translate([x * block_size * 0.35, y * block_size * 0.35, 0]) cylinder(d = d, h = h);
}

module channel(step) {
    floor_shift = -[0, 0, step[2]];
    hull() for (p = [step[0], step[1]]) translate(p + floor_shift) sphere(d = channel_d);
    // The drop from the block above, and the exit down to the block below.
    translate(step[0] + floor_shift) cylinder(r = channel_d / 2, h = block_h);
    exit = step[1] + floor_shift;
    translate([exit.x, exit.y, -0.01]) cylinder(r1 = channel_d / 2 + 1, r2 = channel_d / 2, h = exit.z + 0.01);
}

module block(i) {
    newest = colours[i % len(colours)];
    color(newest) difference() {
        union() {
            translate([-block_size / 2, -block_size / 2, 0]) cube([block_size, block_size, block_h]);
            translate([0, 0, block_h]) pegs();
        }
        channel(steps[i]);
        translate([0, 0, -0.01]) pegs(h = peg_h + 0.5, d = peg_dia + 2 * peg_gap);
        if (cutaway) color(newest) translate([-block_size, 0, -1]) cube([2 * block_size, block_size, block_h + peg_h + 2]);
    }
}

module base() {
    color(colour_base) difference() {
        translate([-block_size / 2, -block_size / 2, -8]) cube([block_size, block_size, 8]);
        translate([0, 0, -8.01]) pegs(h = peg_h + 0.5, d = peg_dia + 2 * peg_gap);
    }
    color(colour_cup) translate([block_size * 0.3, 0, -8]) difference() {
        cylinder(d1 = channel_d + 10, d2 = channel_d + 4, h = 8);
        translate([0, 0, 8]) sphere(r = channel_d / 2);
    }
}

echo(block = block_size, channel_drop = channel_drop, stack_height = blocks * block_h);
echo(run_length = path_time(run_path), points = len(run_path), tan_slope = tan(atan(channel_drop)));

if (part == "all" || part == "base") base();
if (part == "all" || part == "block")
    for (i = [0:blocks - 1]) {
        spot = layout == "print" ? [(i + 1) * (block_size + 10), 0, 0] : [0, 0, 0];
        translate(spot + [0, 0, steps[i][2] * explode]) block(i);
    }
if (part == "all" && layout == "assembled")
    color(colour_marble) translate(marble_at($t)) sphere(r = marble_d / 2, $fn = marble_fn);
// A cone to a point marks the top of the run.
if (part == "all") translate([0, 0, blocks * block_h * explode + peg_h]) rotate(45) cylinder(d1 = 6, d2 = 0, h = 6);
// Keep min, max, abs and floor in use, as the original's sizing does.
echo(widest = max(block_size, channel_d), narrowest = min(peg_dia, marble_d), level = floor(abs(-blocks / 2)));
