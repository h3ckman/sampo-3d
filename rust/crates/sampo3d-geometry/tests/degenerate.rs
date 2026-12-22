// SPDX-License-Identifier: MPL-2.0
//! Bad and degenerate inputs never panic: they make an empty solid or a failed one.

use sampo3d_generators::BuildError;
use sampo3d_geometry::{
    Extrude, GeometryError, Join, MAX_DIVISIONS, MAX_SEGMENTS, Mesh, Shape, Solid,
};

const NAN: f64 = f64::NAN;
const INF: f64 = f64::INFINITY;

fn failed(solid: Solid) {
    assert!(
        matches!(solid.error(), Some(GeometryError::InvalidInput { .. })),
        "expected an invalid input, got {solid:?}"
    );
    assert!(solid.is_empty());
    assert!(solid.to_mesh().is_empty());
}

fn empty(solid: Solid) {
    assert!(solid.error().is_none(), "unexpected {:?}", solid.error());
    assert!(solid.is_empty(), "expected empty, got {solid:?}");
    assert_eq!(solid.piece_count(), 0);
    assert!(solid.bounds().is_none());
}

#[test]
fn bad_sizes_fail() {
    for size in [[NAN, 1.0, 1.0], [-1.0, 1.0, 1.0], [INF, 1.0, 1.0]] {
        failed(Solid::cube(size));
        failed(Solid::cube_centered(size));
    }
    failed(Solid::cylinder(NAN, 1.0));
    failed(Solid::cylinder(1.0, -1.0));
    failed(Solid::cone(1.0, 1.0, -2.0));
    failed(Solid::sphere(NAN));
    failed(Solid::sphere(-1.0));
    for segments in [0, 1, 2, u32::MAX] {
        failed(Solid::cylinder_segments(1.0, 1.0, 1.0, segments));
        failed(Solid::sphere_segments(1.0, segments));
        failed(Shape::circle_segments(1.0, segments).extrude(1.0));
        failed(Shape::rectangle([1.0, 1.0]).revolve_with(360.0, segments));
    }
    failed(Shape::circle(NAN).extrude(1.0));
    failed(Shape::rectangle([-1.0, 1.0]).extrude(1.0));
    failed(Shape::rounded_rectangle([1.0, 1.0], NAN).extrude(1.0));
    failed(Shape::rounded_rectangle([1.0, 1.0], -0.5).extrude(1.0));
    failed(Shape::polygon(&[[0.0, 0.0], [NAN, 0.0], [1.0, 1.0]]).extrude(1.0));
}

#[test]
fn zero_sizes_are_empty() {
    empty(Solid::cube([0.0, 1.0, 1.0]));
    empty(Solid::cylinder(0.0, 1.0));
    empty(Solid::cylinder(1.0, 0.0));
    empty(Solid::sphere(0.0));
    empty(Shape::rectangle([0.0, 1.0]).extrude(1.0));
    empty(Shape::circle(0.0).extrude(1.0));
    empty(Shape::rectangle([1.0, 1.0]).extrude(0.0));
    empty(Shape::polygon(&[[0.0, 0.0], [1.0, 1.0]]).extrude(1.0));
    empty(Shape::polygon(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]).extrude(1.0));
    empty(Shape::polygon(&[]).extrude(1.0));
    empty(Shape::empty().extrude(1.0));
    empty(Shape::empty().revolve());
    // Wholly at negative X: nothing to turn.
    empty(
        Shape::rectangle([1.0, 1.0])
            .translate([-2.0, 0.0])
            .revolve(),
    );
    empty(Shape::rectangle([1.0, 1.0]).revolve_with(0.0, 96));
    empty(Solid::union_all(&[]));
    empty(Solid::empty().union(&Solid::empty()));
    empty(Solid::cube([1.0; 3]).scale([0.0, 1.0, 1.0]));
    empty(Solid::cube([1.0; 3]).difference(&Solid::cube([1.0; 3])));
    empty(Solid::cube([1.0; 3]).intersection(&Solid::cube([1.0; 3]).translate([5.0, 0.0, 0.0])));
    // Too few points, or all in one plane, hold no volume.
    empty(Solid::hull_points(&[
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    ]));
    empty(Solid::hull_points(&[
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
    ]));
    empty(Solid::hull_all(&[]));
    empty(Solid::empty().hull());
    assert!(Shape::union_all(&[]).is_empty());
    assert!(Shape::hull_all(&[]).is_empty());
    assert!(Shape::rectangle([1.0, 1.0]).scale([0.0, 1.0]).is_empty());
    assert!(
        Shape::rectangle([2.0, 2.0])
            .offset(-5.0, Join::Round)
            .is_empty()
    );
    assert!(
        Shape::polygon(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]])
            .hull()
            .is_empty()
    );
    // A split of an empty solid gives two empty ones.
    let (a, b) = Solid::empty().split_by_plane([0.0, 0.0, 1.0], 0.0);
    empty(a);
    empty(b);
    // A plane that misses the solid leaves it all on one side.
    let (above, below) = Solid::cube([1.0; 3]).split_by_plane([0.0, 0.0, 1.0], 5.0);
    empty(above);
    assert!((below.volume() - 1.0).abs() < 1e-12);
}

#[test]
fn bad_operations_fail() {
    let cube = Solid::cube([1.0; 3]);
    failed(cube.translate([INF, 0.0, 0.0]));
    failed(cube.rotate([NAN, 0.0, 0.0]));
    failed(cube.scale([NAN, 1.0, 1.0]));
    failed(cube.mirror([0.0; 3]));
    failed(cube.mirror([1e-200, 0.0, 0.0]));
    failed(cube.trim_by_plane([0.0; 3], 0.0));
    failed(cube.trim_by_plane([0.0, 0.0, 1.0], NAN));
    let (a, b) = cube.split_by_plane([NAN, 0.0, 1.0], 0.0);
    failed(a);
    failed(b);
    failed(Solid::hull_points(&[[NAN; 3]; 4]));

    let square = Shape::rectangle([1.0, 1.0]);
    failed(square.translate([NAN, 0.0]).extrude(1.0));
    failed(square.rotate(INF).extrude(1.0));
    failed(square.scale([1.0, NAN]).extrude(1.0));
    failed(square.mirror([0.0, 0.0]).extrude(1.0));
    failed(square.offset(NAN, Join::Miter).extrude(1.0));
    failed(square.extrude(NAN));
    failed(square.extrude(-1.0));
    failed(square.extrude_with(
        1.0,
        Extrude {
            twist_degrees: NAN,
            ..Extrude::default()
        },
    ));
    failed(square.extrude_with(
        1.0,
        Extrude {
            scale_top: [-1.0, 1.0],
            ..Extrude::default()
        },
    ));
    failed(square.revolve_with(NAN, 96));
    failed(square.revolve_with(-90.0, 96));
}

#[test]
fn bad_meshes_fail() {
    assert!(Solid::from_mesh(&Mesh::default()).is_empty());
    let mut open = Mesh::axis_box([0.0; 3], [1.0; 3]);
    open.triangles.pop();
    assert_eq!(
        Solid::from_mesh(&open).error(),
        Some(&GeometryError::NotManifold)
    );
    let mut out_of_range = Mesh::axis_box([0.0; 3], [1.0; 3]);
    out_of_range.triangles[0][0] = 99;
    assert_eq!(
        Solid::from_mesh(&out_of_range).error(),
        Some(&GeometryError::NotManifold)
    );
    let mut nan = Mesh::axis_box([0.0; 3], [1.0; 3]);
    nan.positions[0][0] = f32::NAN;
    failed(Solid::from_mesh(&nan));
    // Two boxes sharing an edge aren't manifold.
    let mut touching = Mesh::axis_box([0.0; 3], [1.0; 3]);
    touching.append(&Mesh::axis_box([1.0, 1.0, 0.0], [2.0, 2.0, 1.0]));
    assert!(Solid::from_mesh(&touching).error().is_some());
    // Inside out as a whole: closed, but wound the wrong way.
    let inside_out = Mesh::axis_box([0.0; 3], [1.0; 3]).flipped();
    let solid = Solid::from_mesh(&inside_out);
    assert!(
        (solid.volume() - 1.0).abs() < 1e-12,
        "turned the right way out"
    );
}

#[test]
fn errors_carry_through_and_become_build_errors() {
    let bad = Solid::cube([NAN; 3]);
    let good = Solid::cube([1.0; 3]);
    for result in [
        good.union(&bad),
        bad.union(&good),
        good.difference(&bad),
        bad.intersection(&good),
        Solid::union_all(&[good.clone(), bad.clone()]),
        good.difference_all(std::slice::from_ref(&bad)),
        bad.translate([1.0, 0.0, 0.0]),
        bad.hull(),
        Solid::hull_all(&[good.clone(), bad.clone()]),
        bad.split_by_plane([0.0, 0.0, 1.0], 0.5).0,
        Shape::circle(NAN).union(&Shape::circle(1.0)).extrude(1.0),
        Shape::circle(1.0)
            .difference(&Shape::circle(NAN))
            .extrude(1.0),
        Shape::hull_all(&[Shape::circle(NAN)]).extrude(1.0),
        Shape::circle(NAN).offset(1.0, Join::Round).revolve(),
    ] {
        failed(result);
    }
    assert_eq!(bad.decompose().len(), 1);

    let error = bad.check().unwrap_err();
    assert_eq!(error, GeometryError::InvalidInput { what: "cube.size" });
    match BuildError::from(error) {
        BuildError::Failed { finding } => {
            assert_eq!(finding.key, "geometry.invalid_input");
            assert_eq!(finding.arguments["what"], "cube.size");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        BuildError::from(GeometryError::Cancelled),
        BuildError::Cancelled
    );
}

#[test]
fn huge_numbers_do_not_panic() {
    let huge = Solid::cube([1e300; 3]);
    let _ = huge.volume();
    let _ = huge.to_mesh();
    let far = Solid::cube([1.0; 3]).translate([1e300, 0.0, 0.0]);
    let _ = far.union(&Solid::cube([1.0; 3])).to_mesh();
    let _ = Solid::cube([1e-300; 3]).to_mesh();
    let _ = Shape::circle(1e-300).extrude(1e300).to_mesh();
    let _ = Shape::rectangle([1e300, 1e300])
        .offset(1.0, Join::Round)
        .area();
    let _ = Solid::sphere(1e-200).to_mesh();
    let _ = Solid::cube([1.0; 3]).split_by_plane([0.0, 0.0, 1.0], 1e300);
    let _ = Solid::cube([1.0; 3]).rotate([1e300, 0.0, 0.0]).to_mesh();
    let _ = Shape::rectangle([1.0, 1.0]).rotate(-1e300).area();
    failed(Shape::rectangle([1.0, 1.0]).extrude_with(
        1.0,
        Extrude {
            twist_degrees: 1e300,
            divisions: 4,
            ..Extrude::default()
        },
    ));
}

fn invalid_what(solid: &Solid) -> &'static str {
    match solid.error() {
        Some(GeometryError::InvalidInput { what }) => what,
        other => panic!("expected an invalid input, got {other:?}"),
    }
}

/// A regular polygon of `n` points about (`cx`, 0).
fn ring(n: usize, cx: f64) -> Vec<[f64; 2]> {
    (0..n)
        .map(|k| {
            let a = k as f64 * std::f64::consts::TAU / n as f64;
            [cx + 10.0 * a.cos(), 10.0 * a.sin()]
        })
        .collect()
}

#[test]
fn counts_past_the_limits_fail_before_the_kernel() {
    let square = Shape::rectangle([1.0, 1.0]);
    for divisions in [MAX_DIVISIONS + 1, i32::MAX as u32, u32::MAX] {
        let solid = square.extrude_with(
            1.0,
            Extrude {
                divisions,
                ..Extrude::default()
            },
        );
        assert_eq!(invalid_what(&solid), "extrude.options");
    }
    let most = square.extrude_with(
        1.0,
        Extrude {
            divisions: MAX_DIVISIONS,
            ..Extrude::default()
        },
    );
    assert!((most.volume() - 1.0).abs() < 1e-9);

    for segments in [MAX_SEGMENTS + 1, u32::MAX] {
        failed(Solid::sphere_segments(1.0, segments));
        failed(Solid::cylinder_segments(1.0, 1.0, 1.0, segments));
        failed(Shape::circle_segments(1.0, segments).extrude(1.0));
        failed(square.revolve_with(360.0, segments));
    }
    assert!(!Solid::sphere_segments(1.0, MAX_SEGMENTS).is_empty());

    // A detailed outline swept into too many vertices.
    let outline = Shape::polygon(&ring(5000, 0.0));
    let tall = outline.extrude_with(
        1.0,
        Extrude {
            divisions: MAX_DIVISIONS,
            ..Extrude::default()
        },
    );
    assert_eq!(invalid_what(&tall), "extrude.too_large");
    let turned = Shape::polygon(&ring(5000, 20.0)).revolve_with(360.0, MAX_SEGMENTS);
    assert_eq!(invalid_what(&turned), "revolve.too_large");
}

#[test]
fn the_first_error_wins() {
    let bad = Solid::cube([NAN; 3]);
    assert_eq!(invalid_what(&bad.translate([NAN; 3])), "cube.size");
    assert_eq!(invalid_what(&bad.rotate([NAN; 3])), "cube.size");
    assert_eq!(invalid_what(&bad.scale([NAN; 3])), "cube.size");
    assert_eq!(invalid_what(&bad.mirror([0.0; 3])), "cube.size");
    assert_eq!(invalid_what(&bad.trim_by_plane([0.0; 3], NAN)), "cube.size");
    let (a, b) = bad.split_by_plane([0.0; 3], NAN);
    assert_eq!(invalid_what(&a), "cube.size");
    assert_eq!(invalid_what(&b), "cube.size");

    let shape = Shape::circle(NAN);
    for later in [
        shape.translate([NAN; 2]),
        shape.rotate(NAN),
        shape.scale([NAN; 2]),
        shape.mirror([0.0; 2]),
        shape.offset(NAN, Join::Round),
    ] {
        assert_eq!(invalid_what(&later.extrude(NAN)), "circle.radius");
    }
}
