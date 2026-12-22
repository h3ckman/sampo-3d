// SPDX-License-Identifier: MPL-2.0
//! `scad-measure <file>`: the SCAD oracle's measuring tool (`docs/scad/oracle.md`).
//!
//! Reads an STL, 3MF or any other format `sampo3d-formats` reads, in millimetres with Z up,
//! welds exactly equal positions, and prints one line of JSON on standard output:
//!
//! ```json
//! {"format":"stl","parts":1,"triangles":12,"vertices":8,"volume":1000.0,"surface":600.0,
//!  "bounds":{"min":[0.0,0.0,0.0],"max":[10.0,10.0,10.0]},"pieces":1,"watertight":true}
//! ```
//!
//! Volume is signed (positive when wound outward), in cubic millimetres; surface is in square
//! millimetres; pieces are connected surfaces after welding. Exit status: 0 with the JSON, 1 when
//! the file can't be measured (the reason on standard error), 2 on a usage error.
#![forbid(unsafe_code)]

mod measure;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: scad-measure <mesh file>\n\
    Prints the mesh's volume, surface, bounds and pieces as JSON (docs/scad/oracle.md).";

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "-h" || flag == "--help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        [path] => {
            let path = Path::new(path);
            match measure::measure_file(path) {
                Ok(measure) => {
                    println!("{}", measure::to_json(&measure));
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("scad-measure: {}: {error}", path.display());
                    ExitCode::from(1)
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
