// SPDX-License-Identifier: MPL-2.0
#![no_main]
use libfuzzer_sys::fuzz_target;
use sampo3d_formats::{Format, NoResources, ReadOptions, read};

// Any bytes: an error is fine, a panic or a hang is a bug. The budget keeps memory bounded.
fuzz_target!(|data: &[u8]| {
    let options = ReadOptions { maximum_triangles: 100_000, ..ReadOptions::default() };
    let _ = read(data, Format::ThreeMf, &options, &NoResources);
});
