// SPDX-License-Identifier: MPL-2.0
//! Each operation against a number worked out by hand.

use std::f64::consts::PI;

use sampo3d_geometry::{DEFAULT_SEGMENTS, Extrude, Join, Mesh, Shape, Solid};

fn polygon_area(radius: f64, n: u32) -> f64 {
    let n = n as f64;
    n / 2.0 * radius * radius * (2.0 * PI / n).sin()
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not within {tolerance} of {expected}"
    );
}

/// Bounds of the solid's mesh match `min`/`max` within 1 µm, and the mesh is watertight.
fn assert_box(solid: &Solid, min: [f64; 3], max: [f64; 3]) {
    let (lo, hi) = solid.bounds_f64().expect("not empty");
    for k in 0..3 {
        close(lo[k], min[k], 1e-3);
        close(hi[k], max[k], 1e-3);
    }
    assert!(solid.to_mesh().is_watertight(), "watertight");
}

fn cube10() -> Solid {
    Solid::cube([10.0, 10.0, 10.0])
}

#[test]
fn union_of_overlapping_boxes() {
    let u = cube10().union(&cube10().translate([5.0, 5.0, 5.0]));
    close(u.volume(), 1875.0, 1e-9);
    assert_box(&u, [0.0; 3], [15.0; 3]);
    assert_eq!(u.piece_count(), 1);
}

#[test]
fn intersection_and_difference_of_overlapping_boxes() {
    let other = cube10().translate([5.0, 5.0, 5.0]);
    let i = cube10().intersection(&other);
    close(i.volume(), 125.0, 1e-9);
    assert_box(&i, [5.0; 3], [10.0; 3]);
    let d = cube10().difference(&other);
    close(d.volume(), 875.0, 1e-9);
    assert_box(&d, [0.0; 3], [10.0; 3]);
}

#[test]
fn batch_union_and_difference() {
    let cubes: Vec<Solid> = (0..5)
        .map(|k| cube10().translate([k as f64 * 5.0, 0.0, 0.0]))
        .collect();
    let u = Solid::union_all(&cubes);
    close(u.volume(), 30.0 * 100.0, 1e-9);
    assert_box(&u, [0.0; 3], [30.0, 10.0, 10.0]);

    let holes: Vec<Solid> = (0..3)
        .map(|k| Solid::cube([2.0, 2.0, 12.0]).translate([4.0 + 8.0 * k as f64, 4.0, -1.0]))
        .collect();
    let d = u.difference_all(&holes);
    close(d.volume(), 3000.0 - 3.0 * 40.0, 1e-9);
    assert!(Solid::union_all(&[]).is_empty());
}

#[test]
fn disjoint_pieces_decompose() {
    let two = cube10().union(&cube10().translate([20.0, 0.0, 0.0]));
    assert_eq!(two.piece_count(), 2);
    assert_eq!(two.to_mesh().piece_count(), 2);
    let pieces = two.decompose();
    assert_eq!(pieces.len(), 2);
    for p in &pieces {
        close(p.volume(), 1000.0, 1e-9);
    }
}

#[test]
fn primitives() {
    let n = DEFAULT_SEGMENTS;
    let cyl = Solid::cylinder(10.0, 5.0);
    close(cyl.volume(), polygon_area(5.0, n) * 10.0, 1e-9);
    assert_box(&cyl, [-5.0, -5.0, 0.0], [5.0, 5.0, 10.0]);

    // A frustum of similar polygons: h/3 (A1 + A2 + √(A1·A2)).
    let (a1, a2) = (polygon_area(5.0, n), polygon_area(2.0, n));
    let cone = Solid::cone(10.0, 5.0, 2.0);
    close(
        cone.volume(),
        10.0 / 3.0 * (a1 + a2 + (a1 * a2).sqrt()),
        1e-9,
    );
    let point = Solid::cone(9.0, 3.0, 0.0);
    close(point.volume(), 9.0 / 3.0 * polygon_area(3.0, n), 1e-9);

    let sphere = Solid::sphere(10.0);
    let exact = 4.0 / 3.0 * PI * 1000.0;
    assert!(sphere.volume() < exact && sphere.volume() > exact * 0.99);
    assert_box(&sphere, [-10.0; 3], [10.0; 3]);

    let centred = Solid::cube_centered([2.0, 4.0, 6.0]);
    assert_box(&centred, [-1.0, -2.0, -3.0], [1.0, 2.0, 3.0]);

    let hex = Solid::cylinder_segments(1.0, 1.0, 1.0, 6);
    close(hex.volume(), polygon_area(1.0, 6), 1e-12);
}

#[test]
fn transforms() {
    let r = cube10().rotate([0.0, 0.0, 90.0]);
    assert_box(&r, [-10.0, 0.0, 0.0], [0.0, 10.0, 10.0]);
    let m = cube10().mirror([1.0, 0.0, 0.0]);
    assert_box(&m, [-10.0, 0.0, 0.0], [0.0, 10.0, 10.0]);
    close(m.volume(), 1000.0, 1e-9);
    let s = cube10().scale([2.0, 1.0, 0.5]);
    close(s.volume(), 1000.0, 1e-9);
    assert_box(&s, [0.0; 3], [20.0, 10.0, 5.0]);
    let flipped = cube10().scale([-1.0, 1.0, 1.0]);
    close(flipped.volume(), 1000.0, 1e-9);
    assert!(
        flipped.to_mesh().signed_volume() > 0.0,
        "still wound outward"
    );
    let t = cube10().translate([1.0, 2.0, 3.0]);
    assert_box(&t, [1.0, 2.0, 3.0], [11.0, 12.0, 13.0]);
}

#[test]
fn extrude_a_rectangle() {
    let prism = Shape::rectangle([10.0, 20.0]).extrude(5.0);
    close(prism.volume(), 1000.0, 1e-9);
    assert_box(&prism, [0.0; 3], [10.0, 20.0, 5.0]);

    let pyramid = Shape::rectangle_centered([10.0, 10.0]).extrude_with(
        3.0,
        Extrude {
            scale_top: [0.0, 0.0],
            ..Extrude::default()
        },
    );
    close(pyramid.volume(), 100.0, 1e-9);

    let twisted = Shape::rectangle_centered([10.0, 2.0]).extrude_with(
        10.0,
        Extrude {
            twist_degrees: 90.0,
            divisions: 16,
            ..Extrude::default()
        },
    );
    assert!(twisted.to_mesh().is_watertight());
    let (lo, hi) = twisted.bounds_f64().unwrap();
    close(lo[2], 0.0, 1e-9);
    close(hi[2], 10.0, 1e-9);
}

#[test]
fn revolve_a_rectangle_into_a_tube() {
    let n = DEFAULT_SEGMENTS;
    let ring = Shape::rectangle([2.0, 10.0]).translate([3.0, 0.0]);
    let tube = ring.revolve();
    close(
        tube.volume(),
        (polygon_area(5.0, n) - polygon_area(3.0, n)) * 10.0,
        1e-9,
    );
    assert_box(&tube, [-5.0, -5.0, 0.0], [5.0, 5.0, 10.0]);
    assert_eq!(tube.piece_count(), 1);

    // Anything at negative X is cut away: a rectangle across the axis makes a solid cylinder.
    let rod = Shape::rectangle([4.0, 1.0])
        .translate([-2.0, 0.0])
        .revolve();
    close(rod.volume(), polygon_area(2.0, n), 1e-9);

    let half = ring.revolve_with(180.0, n);
    close(half.volume(), tube.volume() / 2.0, 1e-9);
}

#[test]
fn offset_a_square() {
    let square = Shape::rectangle([10.0, 10.0]);
    close(square.offset(1.0, Join::Miter).area(), 144.0, 1e-6);
    close(square.offset(-1.0, Join::Miter).area(), 64.0, 1e-6);
    close(square.offset(-1.0, Join::Round).area(), 64.0, 1e-6);
    // Round corners make up one circle of radius 1.
    let round = square.offset(1.0, Join::Round).area();
    close(round, 140.0 + polygon_area(1.0, DEFAULT_SEGMENTS), 1e-2);
    // Square joins cut each corner flat at the offset distance, between miter and round.
    let flat = square.offset(1.0, Join::Square).area();
    assert!(flat > 140.0 && flat < 144.0, "{flat}");
    let b = square.offset(1.0, Join::Round).bounds().unwrap();
    close(b.min[0], -1.0, 1e-6);
    close(b.max[1], 11.0, 1e-6);
}

#[test]
fn shapes_2d() {
    let n = DEFAULT_SEGMENTS;
    close(Shape::circle(5.0).area(), polygon_area(5.0, n), 1e-9);
    let rr = Shape::rounded_rectangle([20.0, 10.0], 2.0);
    close(rr.area(), 200.0 - 16.0 + polygon_area(2.0, n), 1e-9);
    let b = rr.bounds().unwrap();
    assert_eq!((b.min, b.max), ([0.0, 0.0], [20.0, 10.0]));

    let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    let hole: Vec<[f64; 2]> = vec![[3.0, 3.0], [3.0, 7.0], [7.0, 7.0], [7.0, 3.0]];
    close(
        Shape::polygons(&[outer.clone(), hole.clone()]).area(),
        84.0,
        1e-9,
    );
    // Wound the other way round, as some fonts draw them.
    let cw_outer: Vec<[f64; 2]> = outer.iter().rev().copied().collect();
    let ccw_hole: Vec<[f64; 2]> = hole.iter().rev().copied().collect();
    close(
        Shape::polygons(&[cw_outer.clone(), ccw_hole]).area(),
        84.0,
        1e-9,
    );
    close(Shape::polygon(&cw_outer).area(), 100.0, 1e-9);

    let a = Shape::rectangle([10.0, 10.0]);
    let b = a.translate([5.0, 5.0]);
    close(a.union(&b).area(), 175.0, 1e-9);
    close(a.intersection(&b).area(), 25.0, 1e-9);
    close(a.difference(&b).area(), 75.0, 1e-9);
    close(
        Shape::union_all(&[a.clone(), b.clone()]).area(),
        175.0,
        1e-9,
    );
    close(a.rotate(45.0).area(), 100.0, 1e-9);
    close(a.scale([2.0, 3.0]).area(), 600.0, 1e-9);
    let mirrored = a.mirror([1.0, 0.0]);
    close(mirrored.area(), 100.0, 1e-9);
    assert_eq!(mirrored.bounds().unwrap().min, [-10.0, 0.0]);

    let two = a.union(&a.translate([20.0, 0.0]));
    assert_eq!(two.decompose().len(), 2);
    // The hull of two separate squares fills the gap between them.
    close(two.hull().area(), 300.0, 1e-9);
    close(
        Shape::hull_all(&[a.clone(), a.translate([20.0, 0.0])]).area(),
        300.0,
        1e-9,
    );
    assert_eq!(two.contours().len(), 2);
}

#[test]
fn hull_of_two_spheres() {
    let a = Solid::sphere(2.0);
    let b = Solid::sphere(2.0).translate([10.0, 0.0, 0.0]);
    let hull = Solid::hull_all(&[a.clone(), b.clone()]);
    assert_box(&hull, [-2.0, -2.0, -2.0], [12.0, 2.0, 2.0]);
    assert!(hull.volume() > a.volume() + b.volume());
    let same = a.union(&b).hull();
    close(same.volume(), hull.volume(), 1e-9);

    let tetra = Solid::hull_points(&[
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ]);
    close(tetra.volume(), 1.0 / 6.0, 1e-12);
}

#[test]
fn plane_split_volumes_sum_to_the_whole() {
    let (above, below) = cube10().split_by_plane([0.0, 0.0, 1.0], 3.0);
    close(above.volume(), 700.0, 1e-9);
    close(below.volume(), 300.0, 1e-9);
    assert_box(&above, [0.0, 0.0, 3.0], [10.0; 3]);
    assert_box(&below, [0.0; 3], [10.0, 10.0, 3.0]);

    let holed = cube10().difference(&Solid::cylinder(12.0, 3.0).translate([5.0, 5.0, -1.0]));
    let (a, b) = holed.split_by_plane([1.0, 1.0, 1.0], 8.0);
    close(a.volume() + b.volume(), holed.volume(), 1e-6);
    assert!(a.volume() > 0.0 && b.volume() > 0.0);
    assert!(a.to_mesh().is_watertight() && b.to_mesh().is_watertight());

    let trimmed = cube10().trim_by_plane([0.0, 0.0, -1.0], -4.0);
    close(trimmed.volume(), 400.0, 1e-9);
}

#[test]
fn meshes_in_and_out() {
    let solid = Solid::from_mesh(&Mesh::axis_box([0.0; 3], [2.0, 3.0, 4.0]));
    let solid = solid.check().expect("a closed box");
    close(solid.volume(), 24.0, 1e-9);

    // An unindexed copy, as an STL holds it, is welded first.
    let indexed = Mesh::axis_box([0.0; 3], [1.0; 3]);
    let mut soup = Mesh::default();
    for t in &indexed.triangles {
        let base = soup.positions.len() as u32;
        soup.positions
            .extend(t.iter().map(|&i| indexed.positions[i as usize]));
        soup.triangles.push([base, base + 1, base + 2]);
    }
    close(Solid::from_mesh(&soup).volume(), 1.0, 1e-9);

    let part = cube10().difference(&Solid::sphere(4.0).translate([5.0, 5.0, 10.0]));
    let mesh = part.to_mesh();
    assert!(mesh.is_watertight());
    close(mesh.signed_volume(), part.volume(), 1e-3);
    let again = Solid::from_mesh(&mesh).check().expect("round trip");
    close(again.volume(), part.volume(), 1e-3);
}

#[test]
fn solids_and_shapes_cross_threads() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Solid>();
    send_sync::<Shape>();
}
