// SPDX-License-Identifier: MPL-2.0
// Fixture: string functions.
// Exercises: str (numbers formatted as echo formats them), chr, ord, string indexing.
// Phase: S1
// Oracle: echo
echo(str = str("a", 1, 2.5, true, [1, 2], undef));
echo(str_numbers = str(1 / 3, 1e6, 1e-6, 123456789, -0));
echo(chr = chr(65), chr_list = chr([72, 105]), chr_unicode = chr(8364));
echo(ord = ord("A"), ord_unicode = ord("€"), ord_long = ord("ab"));
echo(each_char = [for (c = "héllo") c]);
