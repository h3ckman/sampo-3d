# Dependencies and pins

- A pin is a flag, not a footnote. When the newest release of a dependency or tool won't build under a pin (a toolchain, `rust-version`, an Xcode or OS version), tell Alex in the report and open or update an issue, naming what's held back and what moving would take. Never write "the newest that builds under the pin" into code, docs or decisions without that issue's link.
- `rust-version` equals the toolchain pin; a hand-written upper bound on a dependency (`<4.2`) needs an issue link beside it.
- New dependencies and tools start at their current release.
- Every license claim names the file that states it; lists of licenses are read from that file, never from memory or a summary.
