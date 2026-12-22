// SPDX-License-Identifier: MPL-2.0
// Numbers probe: degenerate ranges, alone in their file so a hang or an error here can't cost the
// other probes their results.
// Phase: S0
// Oracle: echo
echo(start_above_end = [for (x = [3:1]) x], start_above_end_step = [for (x = [3:1:1]) x]);
echo(wrong_way = [for (x = [0:-1:3]) x], one = [for (x = [2:2]) x]);
echo(zero_step = [for (x = [0:0:1]) x]);
echo(nan_step = [for (x = [0:0 / 0:1]) x]);
