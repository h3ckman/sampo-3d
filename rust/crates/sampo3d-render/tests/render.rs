// SPDX-License-Identifier: MPL-2.0
//! Scenes drawn offscreen and compared with snapshots, and picking. Needs a GPU: without one
//! the tests pass with a note, or fail with VKR_REQUIRE_GPU=1.
//!
//! Snapshots (`tests/snapshots/*.png`) are compared only on lavapipe (Linux CI, or with
//! VKR_SNAPSHOTS=1), since other GPUs rasterise a little differently. VKR_RECORD_SNAPSHOTS=1
//! writes them; a missing or different one is written to `target/snapshots/` and fails.

use std::path::PathBuf;

use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use glam::{Mat4, Vec3};
use sampo3d_render::{BedStyle, Context, FrameInput, HandleShape, Scene, Target, flags};

fn context() -> Option<Context> {
    match Context::new_blocking(None) {
        Ok(c) => Some(c),
        Err(e) if std::env::var("VKR_REQUIRE_GPU").is_err() => {
            eprintln!("no GPU, skipped: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

const SIZE: u32 = 256;

/// A 20 mm cube from the origin, as 8 shared vertices.
fn cube(size: f32) -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for k in 0..8 {
        positions.extend([
            (k & 1) as f32 * size,
            ((k >> 1) & 1) as f32 * size,
            ((k >> 2) & 1) as f32 * size,
        ]);
    }
    let indices = vec![
        0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6,
        1, 3, 5, 3, 7, 5,
    ];
    (positions, indices)
}

/// A UV sphere of `radius` with normals, centred on the origin.
fn sphere(radius: f32) -> (Vec<f32>, Vec<f32>, Vec<u32>) {
    let (rings, sides) = (24u32, 48u32);
    let (mut positions, mut normals, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..=rings {
        let theta = i as f32 / rings as f32 * std::f32::consts::PI;
        for j in 0..=sides {
            let phi = j as f32 / sides as f32 * std::f32::consts::TAU;
            let n = Vec3::new(
                theta.sin() * phi.cos(),
                theta.sin() * phi.sin(),
                theta.cos(),
            );
            positions.extend((n * radius).to_array());
            normals.extend(n.to_array());
        }
    }
    for i in 0..rings {
        for j in 0..sides {
            let a = i * (sides + 1) + j;
            let b = a + sides + 1;
            indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (positions, normals, indices)
}

fn frame() -> FrameInput {
    let view = look_at_mat4(
        Vec3::new(110.0, -170.0, 230.0),
        Vec3::new(110.0, 100.0, 0.0),
        Vec3::Z,
    );
    let projection = perspective(40f32.to_radians(), 1.0, 1.0, 2000.0);
    FrameInput {
        view: view.to_cols_array(),
        projection: projection.to_cols_array(),
        ..Default::default()
    }
}

/// A bed, a flat cube, a smooth selected sphere half off the plate, and move handles.
fn plate(context: &Context) -> (Scene, u32, u32) {
    let mut scene = Scene::new();
    scene.set_bed(context, [200.0, 200.0, 200.0], 10.0).unwrap();
    let (positions, indices) = cube(20.0);
    let cube = scene
        .meshes()
        .add(context, &positions, None, 3, &indices)
        .unwrap();
    let at = Mat4::from_translation(Vec3::new(70.0, 90.0, 0.0));
    scene
        .meshes()
        .set(cube, &at.to_cols_array(), [0.8, 0.5, 0.2, 1.0], 0)
        .unwrap();
    let (positions, normals, indices) = sphere(15.0);
    let ball = scene
        .meshes()
        .add(context, &positions, Some(&normals), 3, &indices)
        .unwrap();
    let at = Mat4::from_translation(Vec3::new(195.0, 120.0, 15.0));
    scene
        .meshes()
        .set(
            ball,
            &at.to_cols_array(),
            [0.55, 0.62, 0.72, 1.0],
            flags::SELECTED,
        )
        .unwrap();
    let arrow = |at: Vec3, turn: f32, color| {
        (
            HandleShape::Arrow,
            (Mat4::from_translation(at)
                * Mat4::from_rotation_z(turn)
                * Mat4::from_scale(Vec3::splat(30.0)))
            .to_cols_array(),
            color,
        )
    };
    scene.handles(context).set(&[
        arrow(Vec3::new(130.0, 90.0, 10.0), 0.0, [0.9, 0.15, 0.1, 1.0]),
        arrow(
            Vec3::new(80.0, 130.0, 10.0),
            std::f32::consts::FRAC_PI_2,
            [0.15, 0.75, 0.2, 1.0],
        ),
    ]);
    (scene, cube, ball)
}

fn snapshot(context: &Context, name: &str, pixels: &[u8]) {
    let lavapipe = context
        .adapter_description()
        .to_lowercase()
        .contains("llvmpipe");
    if !lavapipe && std::env::var("VKR_SNAPSHOTS").is_err() {
        eprintln!(
            "{name}: snapshots are compared on lavapipe only; skipped on {}",
            context.adapter_description()
        );
        return;
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let expected_path = manifest.join("tests/snapshots").join(format!("{name}.png"));
    if std::env::var("VKR_RECORD_SNAPSHOTS").is_ok() {
        write_png(&expected_path, pixels);
        return;
    }
    let actual_path = manifest
        .join("../../target/snapshots")
        .join(format!("{name}.png"));
    let Some(expected) = read_png(&expected_path) else {
        write_png(&actual_path, pixels);
        panic!(
            "{name}: no snapshot yet; this run's is in {}",
            actual_path.display()
        );
    };
    // A little room for rasteriser and driver versions: channels within 3 levels, and at
    // most 0.5 % of pixels further apart.
    let different = expected
        .chunks(4)
        .zip(pixels.chunks(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 3))
        .count();
    if expected.len() != pixels.len() || different * 200 > (SIZE * SIZE) as usize {
        write_png(&actual_path, pixels);
        panic!(
            "{name}: {different} pixels differ from the snapshot; this run's is in {}",
            actual_path.display()
        );
    }
}

fn read_png(path: &std::path::Path) -> Option<Vec<u8>> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    Some(pixels)
}

fn write_png(path: &std::path::Path, pixels: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), SIZE, SIZE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(pixels)
        .unwrap();
}

#[test]
fn draws_a_plate() {
    let Some(context) = context() else { return };
    let (mut scene, _, _) = plate(&context);
    let mut target = Target::offscreen(&context, SIZE, SIZE).unwrap();
    target.draw(&context, &mut scene, &frame()).unwrap();
    let pixels = target.read_pixels(&context).unwrap();
    assert_ne!(
        pixels[0..3],
        pixels[((SIZE / 2 * SIZE + SIZE / 2) * 4) as usize..][..3],
        "the bed shows in the middle"
    );
    snapshot(&context, "plate", &pixels);
}

#[test]
fn draws_an_empty_scene_as_background() {
    let Some(context) = context() else { return };
    let mut target = Target::offscreen(&context, SIZE, SIZE).unwrap();
    target.draw(&context, &mut Scene::new(), &frame()).unwrap();
    let pixels = target.read_pixels(&context).unwrap();
    assert!(pixels.chunks(4).all(|p| p == &pixels[0..4]));
}

#[test]
fn picks_objects_and_the_point_under_them() {
    let Some(context) = context() else { return };
    let (mut scene, cube, _) = plate(&context);
    let frame = frame();
    let mut target = Target::offscreen(&context, SIZE, SIZE).unwrap();
    // Where the cube's top centre lands on screen.
    let view_projection =
        Mat4::from_cols_array(&frame.projection) * Mat4::from_cols_array(&frame.view);
    let clip = view_projection.project_point3(Vec3::new(80.0, 100.0, 20.0));
    let (x, y) = (
        (clip.x + 1.0) / 2.0 * SIZE as f32,
        (1.0 - clip.y) / 2.0 * SIZE as f32,
    );
    let pick = target
        .pick(&context, &mut scene, &frame, x, y)
        .unwrap()
        .expect("the cube is there");
    assert_eq!(pick.layer, scene.meshes_id().unwrap());
    assert_eq!(pick.object, cube);
    let p = Vec3::from_array(pick.point);
    assert!((p - Vec3::new(80.0, 100.0, 20.0)).length() < 2.0, "{p}");
    assert!(
        target
            .pick(&context, &mut scene, &frame, 1.0, 1.0)
            .unwrap()
            .is_none(),
        "nothing in the corner"
    );
}

#[test]
fn reports_objects_outside_the_volume() {
    let Some(context) = context() else { return };
    let (scene, cube, ball) = plate(&context);
    assert!(!scene.is_outside_volume(cube));
    assert!(scene.is_outside_volume(ball));
}

/// A styled bed with a red volume, a cube with a translucent footprint and face highlight,
/// and a turn-and-scale gizmo built from cylinders, cones, cubes and tori.
fn tools_plate(context: &Context) -> Scene {
    let mut scene = Scene::new();
    let style = BedStyle {
        plate: [0.05, 0.05, 0.05, 1.0],
        minor: [0.1, 0.1, 0.1, 1.0],
        major: [0.2, 0.2, 0.2, 1.0],
        volume: [0.8, 0.05, 0.05, 1.0],
        major_every: 5,
    };
    scene
        .set_bed_styled(context, [200.0, 200.0, 200.0], 10.0, &style)
        .unwrap();
    let (positions, indices) = cube(30.0);
    let id = scene
        .meshes()
        .add(context, &positions, None, 3, &indices)
        .unwrap();
    let at = Mat4::from_translation(Vec3::new(85.0, 85.0, 0.0));
    scene
        .meshes()
        .set(id, &at.to_cols_array(), [0.62, 0.68, 0.75, 1.0], 0)
        .unwrap();
    // The footprint, green at 35 %, and the top face in the accent at 70 %.
    let quad = |z: f32, lo: f32, hi: f32, color: [f32; 4]| -> Vec<[f32; 7]> {
        [[lo, lo], [hi, lo], [hi, hi], [lo, lo], [hi, hi], [lo, hi]]
            .iter()
            .map(|[x, y]| [*x, *y, z, color[0], color[1], color[2], color[3]])
            .collect()
    };
    let mut highlights = quad(0.15, 80.0, 120.0, [0.1, 0.8, 0.2, 0.35]);
    highlights.extend(quad(30.3, 85.0, 115.0, [0.0, 0.4, 1.0, 0.7]));
    scene.highlights(context).set(context, &highlights).unwrap();
    let centre = Vec3::new(100.0, 100.0, 15.0);
    let place = |shape, m: Mat4, color| (shape, m.to_cols_array(), color);
    let red = [0.9, 0.15, 0.1, 1.0];
    let blue = [0.15, 0.4, 1.0, 1.0];
    scene.handles(context).set(&[
        // A scale arm along +X: a shaft and a cube tip.
        place(
            HandleShape::Cylinder,
            Mat4::from_translation(centre + Vec3::new(25.0, 0.0, 0.0))
                * Mat4::from_scale(Vec3::new(40.0, 2.0, 2.0)),
            red,
        ),
        place(
            HandleShape::Cube,
            Mat4::from_translation(centre + Vec3::new(48.0, 0.0, 0.0))
                * Mat4::from_scale(Vec3::splat(6.0)),
            red,
        ),
        // A move arrow along +Y: a cone tip.
        place(
            HandleShape::Cone,
            Mat4::from_translation(centre + Vec3::new(0.0, 45.0, 0.0))
                * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
                * Mat4::from_scale(Vec3::new(10.0, 6.0, 6.0)),
            [0.15, 0.75, 0.2, 1.0],
        ),
        // A turn ring about Z.
        place(
            HandleShape::Torus,
            Mat4::from_translation(centre) * Mat4::from_scale(Vec3::splat(35.0)),
            blue,
        ),
    ]);
    scene
}

#[test]
fn draws_highlights_a_styled_bed_and_gizmo_shapes() {
    let Some(context) = context() else { return };
    let mut scene = tools_plate(&context);
    let mut target = Target::offscreen(&context, SIZE, SIZE).unwrap();
    target.draw(&context, &mut scene, &frame()).unwrap();
    let pixels = target.read_pixels(&context).unwrap();
    // Highlights draw nothing until set, and can be cleared again.
    scene.highlights(&context).set(&context, &[]).unwrap();
    target.draw(&context, &mut scene, &frame()).unwrap();
    assert_ne!(
        pixels,
        target.read_pixels(&context).unwrap(),
        "the highlights showed"
    );
    snapshot(&context, "tools_plate", &pixels);
}

#[test]
fn refuses_highlights_that_are_not_whole_triangles() {
    let Some(context) = context() else { return };
    let mut scene = Scene::new();
    assert!(
        scene
            .highlights(&context)
            .set(&context, &[[0.0; 7]; 4])
            .is_err()
    );
}

#[test]
fn handles_hide_each_other_but_not_behind_the_scene() {
    let Some(context) = context() else { return };
    let mut scene = Scene::new();
    // A big cube between the camera and a handle: the handle still shows.
    let (positions, indices) = cube(200.0);
    let id = scene
        .meshes()
        .add(&context, &positions, None, 3, &indices)
        .unwrap();
    let at = Mat4::from_translation(Vec3::new(10.0, -60.0, -50.0));
    scene
        .meshes()
        .set(id, &at.to_cols_array(), [0.5, 0.5, 0.5, 1.0], 0)
        .unwrap();
    let green = [0.0, 1.0, 0.0, 1.0];
    scene.handles(&context).set(&[(
        HandleShape::Cube,
        (Mat4::from_translation(Vec3::new(110.0, 100.0, 0.0))
            * Mat4::from_scale(Vec3::splat(40.0)))
        .to_cols_array(),
        green,
    )]);
    let frame = frame();
    let mut target = Target::offscreen(&context, SIZE, SIZE).unwrap();
    target.draw(&context, &mut scene, &frame).unwrap();
    let pixels = target.read_pixels(&context).unwrap();
    let view_projection =
        Mat4::from_cols_array(&frame.projection) * Mat4::from_cols_array(&frame.view);
    let clip = view_projection.project_point3(Vec3::new(110.0, 100.0, 0.0));
    let (x, y) = (
        ((clip.x + 1.0) / 2.0 * SIZE as f32) as usize,
        ((1.0 - clip.y) / 2.0 * SIZE as f32) as usize,
    );
    let p = &pixels[(y * SIZE as usize + x) * 4..][..4];
    assert!(
        p[1] > 120 && p[0] < 100,
        "the handle shows over the cube: {p:?}"
    );
}
