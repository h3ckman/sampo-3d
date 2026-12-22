// SPDX-License-Identifier: MPL-2.0
// Fixture: list functions.
// Exercises: len, concat, lookup (interpolates and clamps), search (its match modes).
// Phase: S1
// Oracle: echo
echo(len = [len([1, 2, 3]), len("abcd"), len([])], len_num = len(5));
echo(concat = concat([1, 2], [3], 4, "s", [[5]]));
table = [[0, 0], [10, 100], [20, 400]];
echo(lookup = [for (x = [-5, 0, 5, 10, 15, 25]) lookup(x, table)]);
echo(search_char = search("a", "banana"), search_all = search("a", "banana", 0));
echo(search_list = search([3], [1, 3, 5, 3]), search_str = search("an", "banana"));
data = [["apple", 1], ["pear", 2], ["plum", 3]];
echo(search_key = search(["pear"], data), search_col = search(2, data, 1, 1));
