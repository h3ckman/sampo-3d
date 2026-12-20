// SPDX-License-Identifier: MPL-2.0
//! G1's exit check: a 20 mm cube minus a 10 mm cylinder through it, built by a generator.

use std::f64::consts::PI;
use std::time::Instant;

use sampo3d_generators::{Build, BuildError, CancelFlag, Context, Generator, Parts, Registry};
use sampo3d_geometry::{DEFAULT_SEGMENTS, Solid};

/// The area of a regular n-gon whose vertices lie on a circle of `radius`.
fn polygon_area(radius: f64, n: u32) -> f64 {
    let n = n as f64;
    n / 2.0 * radius * radius * (2.0 * PI / n).sin()
}

/// A cube with a round hole through it.
#[derive(Generator)]
#[generator(id = "test-holed-cube", version = 1, core = "1.0", title = "Holed Cube",
            category = "basic", keywords = ["test"], group(id = "size", title = "Size"),
            output(id = "part", title = "Part"))]
struct HoledCube {
    /// The length of each edge.
    #[setting(group = "size", unit = "mm", range = 1.0..=200.0, default = 20.0)]
    size: f64,
    /// The hole's diameter.
    #[setting(group = "size", unit = "mm", range = 0.5..=100.0, default = 10.0)]
    hole: f64,
}

impl Build for HoledCube {
    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        let s = self.size;
        let cube = Solid::cube([s, s, s]);
        let hole = Solid::cylinder(s + 2.0, self.hole / 2.0).translate([s / 2.0, s / 2.0, -1.0]);
        let part = cube.difference_all_checked(&[hole], cx)?;
        Ok(Parts::one("part", part.to_mesh()))
    }
}

fn exit_check_part() -> Solid {
    let cube = Solid::cube([20.0, 20.0, 20.0]);
    let hole = Solid::cylinder(22.0, 5.0).translate([10.0, 10.0, -1.0]);
    cube.difference(&hole)
}

#[test]
fn a_cube_minus_a_cylinder_is_one_watertight_piece_of_the_right_volume() {
    let part = exit_check_part().check().expect("no error");
    let expected = 8000.0 - polygon_area(5.0, DEFAULT_SEGMENTS) * 20.0;

    let mesh = part.to_mesh();
    let stats = mesh.stats();
    assert!(stats.watertight, "watertight");
    assert_eq!(stats.pieces, 1);
    assert_eq!(part.piece_count(), 1);
    assert!(
        (stats.volume - expected).abs() / expected < 1e-3,
        "mesh volume {} vs {expected}",
        stats.volume
    );
    assert!(
        (part.volume() - expected).abs() / expected < 1e-3,
        "solid volume {} vs {expected}",
        part.volume()
    );

    let bounds = stats.bounds.expect("bounds");
    for axis in 0..3 {
        assert!(bounds.min[axis].abs() < 1e-3, "min {:?}", bounds.min);
        assert!(
            (bounds.max[axis] - 20.0).abs() < 1e-3,
            "max {:?}",
            bounds.max
        );
    }
    println!(
        "exit check: volume {:.6} mm³ (expected {expected:.6}, off by {:.2e}), bounds {:?}..{:?}, \
         {} triangles",
        stats.volume,
        (stats.volume - expected).abs() / expected,
        bounds.min,
        bounds.max,
        stats.triangles
    );
}

#[test]
fn a_generator_builds_the_part_through_the_registry() {
    let mut registry = Registry::new();
    registry.register::<HoledCube>().unwrap();
    let built = registry
        .build(
            "test-holed-cube",
            &serde_json::json!({}),
            &Context::default(),
        )
        .expect("builds");
    let stats = built.parts.stats();
    let expected = 8000.0 - polygon_area(5.0, DEFAULT_SEGMENTS) * 20.0;
    assert!(stats.watertight);
    assert_eq!(stats.pieces, 1);
    assert!((stats.volume - expected).abs() / expected < 1e-3);
}

#[test]
fn a_cancelled_generator_build_stops() {
    let mut registry = Registry::new();
    registry.register::<HoledCube>().unwrap();
    let flag = CancelFlag::new();
    flag.cancel();
    let cx = Context::default().with_cancel(flag);
    let result = registry.build("test-holed-cube", &serde_json::json!({}), &cx);
    assert_eq!(result.unwrap_err(), BuildError::Cancelled);
}

/// The exit-check part's build time; run with
/// `cargo test --release -p sampo3d-geometry --test exit_check -- --ignored --nocapture`.
#[test]
#[ignore]
fn exit_check_build_time() {
    let runs = 50;
    let _ = exit_check_part().to_mesh();
    let start = Instant::now();
    for _ in 0..runs {
        let mesh = exit_check_part().to_mesh();
        assert!(!mesh.is_empty());
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
    println!("exit-check part (build, boolean, mesh out): {each:.3} ms per build over {runs} runs");
}
