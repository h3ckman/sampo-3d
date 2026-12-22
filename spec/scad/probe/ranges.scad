// SPDX-License-Identifier: MPL-2.0
// Numbers probe: ranges with steps that binary floating point can't hold exactly. For each: how
// many elements, and every bit of the last one.
// Phase: S0
// Oracle: echo
include <_exact.scad>

module probe(name, values) {
    echo(name = name, count = len(values), last = values[len(values) - 1],
         last_bits = exact(values[len(values) - 1]), values = values);
}
probe("0:0.1:1", [for (x = [0:0.1:1]) x]);
probe("0:0.1:0.3", [for (x = [0:0.1:0.3]) x]);
probe("0:0.2:1", [for (x = [0:0.2:1]) x]);
probe("0:0.3:0.9", [for (x = [0:0.3:0.9]) x]);
probe("0:0.7:7", [for (x = [0:0.7:7]) x]);
probe("0:1/3:1", [for (x = [0:1 / 3:1]) x]);
probe("0:0.01:1", [for (x = [0:0.01:1]) x]);
probe("0:0.001:1", [for (x = [0:0.001:1]) x]);
probe("-1:0.1:1", [for (x = [-1:0.1:1]) x]);
probe("1:-0.1:0", [for (x = [1:-0.1:0]) x]);
probe("10:-0.3:0", [for (x = [10:-0.3:0]) x]);
probe("0.1:0.1:0.5", [for (x = [0.1:0.1:0.5]) x]);
probe("0:0.25:1", [for (x = [0:0.25:1]) x]);
probe("1e15:0.5:1e15+3", [for (x = [1e15:0.5:1e15 + 3]) x]);
echo(second_element_bits = [for (x = [0:0.1:0.3]) exact(x)]);
