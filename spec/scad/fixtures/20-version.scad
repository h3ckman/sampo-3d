// SPDX-License-Identifier: MPL-2.0
// Fixture: version.
// Exercises: version() and version_num(). The oracle prints 2026.11's; our engine reports
//   2021.01 (the plan's AD-5), so this file's echo is expected to differ.
// Phase: S1
// Oracle: echo
echo(version = version(), version_num = version_num());
echo(at_least_2021 = version_num() >= 20210100);
