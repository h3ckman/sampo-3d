// SPDX-License-Identifier: MPL-2.0
//! `scad-measure` run as the oracle runs it, on meshes of known volume: the format fixtures and
//! solids from the geometry core, written as binary STL.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sampo3d_geometry::Solid;
use serde_json::Value;

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_scad-measure"))
        .args(args)
        .output()
        .expect("the test can start the binary it built")
}

fn measure(path: &Path) -> Value {
    let output = run(&[path.as_os_str()]);
    assert!(
        output.status.success(),
        "scad-measure failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("scad-measure prints JSON")
}

fn format_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../spec/formats/fixtures")
        .join(name)
}

/// Writes `solid` as a binary STL in the temporary folder, as OpenSCAD's `binstl` export does:
/// each triangle with its own three corners.
fn write_stl(solid: &Solid, name: &str) -> PathBuf {
    let mesh = solid.to_mesh();
    let mut bytes = vec![0u8; 80];
    bytes.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    for t in &mesh.triangles {
        bytes.extend_from_slice(&[0u8; 12]);
        for &i in t {
            for c in mesh.positions[i as usize] {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0u8; 2]);
    }
    let path = std::env::temp_dir().join(format!(
        "scad-measure-test-{}-{name}.stl",
        std::process::id()
    ));
    std::fs::write(&path, bytes).expect("the temporary folder is writable");
    path
}

fn assert_close(actual: &Value, expected: f64, relative: f64) {
    let actual = actual.as_f64().expect("a number");
    assert!(
        (actual - expected).abs() <= expected.abs() * relative,
        "{actual} is not within {relative} of {expected}"
    );
}

#[test]
fn the_binary_cube_fixture_is_one_closed_piece_of_1000_cubic_millimetres() {
    let json = measure(&format_fixture("cube-binary.stl"));
    assert_close(&json["volume"], 1000.0, 1e-12);
    assert_close(&json["surface"], 600.0, 1e-12);
    assert_eq!(json["pieces"], 1);
    assert_eq!(json["watertight"], true);
    assert_eq!(json["bounds"]["min"], serde_json::json!([0.0, 0.0, 0.0]));
    assert_eq!(json["bounds"]["max"], serde_json::json!([10.0, 10.0, 10.0]));
}

#[test]
fn a_3mf_in_inches_is_measured_in_millimetres() {
    let json = measure(&format_fixture("pair-inches.3mf"));
    assert_eq!(json["format"], "3mf");
    assert_eq!(json["parts"], 3);
    assert_close(&json["volume"], 49161.19, 0.001);
    assert_close(&json["bounds"]["max"][0], 101.6, 1e-6);
}

#[test]
fn a_cube_with_a_hole_measures_what_the_geometry_core_says() {
    let solid = Solid::cube([20.0, 20.0, 10.0])
        .difference(&Solid::cylinder_segments(20.0, 4.0, 4.0, 32).translate([10.0, 10.0, -5.0]));
    let json = measure(&write_stl(&solid, "holed-cube"));
    assert_close(&json["volume"], solid.volume(), 1e-6);
    assert_close(&json["surface"], solid.surface_area(), 1e-6);
    assert_eq!(json["pieces"], 1);
    assert_eq!(json["watertight"], true);
}

#[test]
fn a_sphere_measures_what_the_geometry_core_says() {
    let solid = Solid::sphere_segments(10.0, 32);
    let json = measure(&write_stl(&solid, "sphere"));
    assert_close(&json["volume"], solid.volume(), 1e-6);
    assert_close(&json["surface"], solid.surface_area(), 1e-6);
    assert_eq!(json["pieces"], 1);
}

#[test]
fn two_cubes_apart_are_two_pieces() {
    let solid =
        Solid::cube([2.0, 2.0, 2.0]).union(&Solid::cube([1.0; 3]).translate([5.0, 0.0, 0.0]));
    let json = measure(&write_stl(&solid, "two-cubes"));
    assert_eq!(json["pieces"], 2);
    assert_close(&json["volume"], 9.0, 1e-9);
}

#[test]
fn a_missing_file_fails_with_status_1_and_says_why() {
    let output = run(&[std::ffi::OsStr::new("no-such-file.stl")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such-file.stl"));
}

#[test]
fn no_arguments_is_a_usage_error() {
    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("usage:"));
}
