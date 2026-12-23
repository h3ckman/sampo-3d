// SPDX-License-Identifier: MPL-2.0
//! The G-code layer drawn offscreen: beads, hidden line types, scrubbing, travel, the tool
//! marker, a snapshot, and G-code sharing the pass with a mesh. Needs a GPU: without one the
//! tests pass with a note, or fail with VKR_REQUIRE_GPU=1. Snapshots work as in `render.rs`.

use std::path::PathBuf;

use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use glam::{Mat4, Vec3};
use sampo3d_render::layers::GCodeLayer;
use sampo3d_render::layers::gcode::{GCodeState, Palette, Segment, coloring, kind};
use sampo3d_render::{Context, FrameInput, Scene, Target};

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

/// GCodeKitUI's test print: three 20 mm square layers of outer wall, then a diagonal of
/// infill, each layer reached by a travel move. Line type 1 is the wall, 2 the infill.
fn square_tower() -> (Vec<f32>, Vec<Segment>) {
    let mut points = vec![0.0, 0.0, 0.0];
    let mut segments = Vec::new();
    let mut to = |x: f32, y: f32, z: f32, segment: Segment| {
        points.extend_from_slice(&[x, y, z]);
        segments.push(segment);
    };
    for layer in 0..3 {
        let z = 0.2 * (layer + 1) as f32;
        let travel = Segment::new(kind::TRAVEL, 0, 0, 0, 0.0, 0.0, 150.0);
        let wall = Segment::new(kind::EXTRUSION, 1, 0, 0, 0.45, 0.2, 30.0);
        let infill = Segment::new(kind::EXTRUSION, 2, 0, 255, 0.5, 0.2, 100.0);
        to(10.0, 10.0, z, travel);
        to(30.0, 10.0, z, wall);
        to(30.0, 30.0, z, wall);
        to(10.0, 30.0, z, wall);
        to(10.0, 10.0, z, wall);
        to(30.0, 30.0, z, infill);
    }
    (points, segments)
}

/// Big enough that a 0.45 mm bead 60 mm away covers more than a pixel.
const SIZE: u32 = 256;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
/// Near black, so lines and edges that blend with it keep their hue.
const BACKGROUND: [f32; 4] = [0.0, 0.0, 0.004, 1.0];

fn palette() -> Palette {
    Palette {
        features: [RED; 256],
        gradient: [RED; 5],
        tools: [RED; 16],
        travel: GREEN,
        marker: GREEN,
        bed: [0.0, 0.0, 0.0, 1.0],
        background: BACKGROUND,
        visible: [1; 256],
    }
}

/// Looking almost straight down on the tower from 60 mm, with GCodeKitUI's 40° lens.
fn top_down() -> FrameInput {
    let eye = Vec3::new(
        20.0,
        20.0 - 60.0 * 0.05f32.sin(),
        0.4 + 60.0 * 0.05f32.cos(),
    );
    let view = look_at_mat4(eye, Vec3::new(20.0, 20.0, 0.4), Vec3::Z);
    let projection = perspective(40f32.to_radians(), 1.0, 0.6, 1000.0);
    FrameInput {
        view: view.to_cols_array(),
        projection: projection.to_cols_array(),
        background: BACKGROUND,
    }
}

fn all(moves: u32) -> GCodeState {
    GCodeState {
        move_count: moves,
        ..Default::default()
    }
}

struct Counts {
    red: usize,
    green: usize,
    blue: usize,
    background: usize,
}

fn count(pixels: &[u8]) -> Counts {
    let mut counts = Counts {
        red: 0,
        green: 0,
        blue: 0,
        background: 0,
    };
    for p in pixels.as_chunks::<4>().0 {
        let [r, g, b] = [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])];
        // A colour counts where it dominates: edges blend with the background under MSAA,
        // and the specular highlight adds a little white.
        counts.red += usize::from(r > g + 60 && r > b + 60);
        counts.green += usize::from(g > r + 60 && g > b + 60);
        counts.blue += usize::from(b > r + 60 && b > g + 60);
        counts.background += usize::from(r < 40 && g < 40 && b < 40);
    }
    counts
}

fn render(context: &Context, scene: &mut Scene) -> Vec<u8> {
    let mut target = Target::offscreen(context, SIZE, SIZE).expect("target");
    target.draw(context, scene, &top_down()).expect("draw");
    let pixels = target.read_pixels(context).expect("pixels");
    assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
    pixels
}

/// A scene with the tower as its one layer, set to `state` and `palette`.
fn tower(context: &Context, state: GCodeState, palette: &Palette) -> Scene {
    let (points, segments) = square_tower();
    let mut layer = GCodeLayer::new(context, &points, &segments, &[]).expect("layer");
    layer.set(&state, palette).expect("state");
    let mut scene = Scene::new();
    scene.add_layer(Box::new(layer));
    scene
}

#[test]
fn a_frame_draws_the_print_over_the_background() {
    let Some(context) = context() else { return };
    let moves = square_tower().1.len() as u32;
    let mut scene = tower(&context, all(moves), &palette());
    assert!(
        scene.gpu_bytes() >= u64::from(moves) * 28,
        "{} bytes",
        scene.gpu_bytes()
    );
    let pixels = render(&context, &mut scene);
    let counts = count(&pixels);
    assert!(
        counts.red > 20,
        "the square's walls are drawn ({} red pixels)",
        counts.red
    );
    assert!(
        counts.background > (SIZE * SIZE / 2) as usize,
        "most of the frame is background ({})",
        counts.background
    );
    snapshot(&context, "gcode_tower", &pixels);

    let bounds = scene.bounds().expect("bounds");
    assert_eq!(
        (bounds.min, bounds.max),
        (Vec3::new(10.0, 10.0, 0.2), Vec3::new(30.0, 30.0, 0.6)),
        "the extrusions, not the start"
    );

    let mut empty = Scene::new();
    assert_eq!(
        count(&render(&context, &mut empty)).background,
        (SIZE * SIZE) as usize,
        "no layers: only the background"
    );
}

#[test]
fn hidden_line_types_scrubbing_and_travel_moves() {
    let Some(context) = context() else { return };
    let moves = square_tower().1.len() as u32;
    let red = |state: GCodeState, palette: &Palette| {
        count(&render(&context, &mut tower(&context, state, palette))).red
    };
    let green =
        |state: GCodeState| count(&render(&context, &mut tower(&context, state, &palette()))).green;

    let mut hidden = palette();
    hidden.visible[1] = 0;
    hidden.visible[2] = 0;
    assert_eq!(
        red(all(moves), &hidden),
        0,
        "hidden line types draw nothing"
    );

    let walls = red(
        GCodeState {
            first_move: 1,
            move_count: 4,
            ..all(moves)
        },
        &palette(),
    );
    let infill = red(
        GCodeState {
            first_move: 5,
            move_count: 1,
            ..all(moves)
        },
        &palette(),
    );
    assert!(
        walls > infill && infill > 0,
        "a range of moves draws only those ({walls} wall, {infill} infill pixels)"
    );

    // Travel moves run from (0, 0) to the corner, outside the beads.
    assert!(
        green(GCodeState {
            show_travel: 1,
            coloring: coloring::SPEED,
            ..all(moves)
        }) > 0,
        "travel lines show"
    );
    assert_eq!(green(all(moves)), 0, "and only when asked");
    assert!(
        green(GCodeState {
            marker: [20.0, 20.0, 0.6, 4.0],
            ..all(moves)
        }) > 4,
        "the tool marker shows"
    );
}

#[test]
fn bad_ranges_and_buffers_are_errors_not_crashes() {
    let Some(context) = context() else { return };
    let (points, segments) = square_tower();
    assert!(GCodeLayer::new(&context, &points[..6], &segments, &[]).is_err());
    assert!(GCodeLayer::new(&context, &points[..3], &[], &[]).is_err());
    assert!(
        GCodeLayer::new(&context, &points, &segments, &[0.0; 9]).is_err(),
        "grid vertices come in pairs"
    );
    let mut layer = GCodeLayer::new(&context, &points, &segments, &[]).expect("layer");
    let past_the_end = GCodeState {
        first_move: 10,
        move_count: 100,
        ..Default::default()
    };
    assert!(layer.set(&past_the_end, &palette()).is_err());
    let wrapping = GCodeState {
        first_move: u32::MAX,
        move_count: 2,
        ..Default::default()
    };
    assert!(layer.set(&wrapping, &palette()).is_err());
    assert_eq!(
        layer.state().move_count,
        0,
        "a refused state leaves the layer as it was"
    );

    let mut scene = Scene::new();
    scene.add_layer(Box::new(layer));
    let mut target = Target::offscreen(&context, SIZE, SIZE).expect("target");
    target.resize(&context, 32, 48).expect("resize");
    target
        .draw(&context, &mut scene, &top_down())
        .expect("draw after resize");
    assert_eq!(
        target.read_pixels(&context).expect("pixels").len(),
        32 * 48 * 4
    );
}

#[test]
fn g_code_and_a_mesh_share_the_pass_and_its_depth() {
    let Some(context) = context() else { return };
    let moves = square_tower().1.len() as u32;
    let mut scene = tower(&context, all(moves), &palette());
    // A blue slab 2 mm above the tower, covering its left half: it hides what's under it.
    let positions = [
        10.0, 5.0, 3.0, 20.0, 5.0, 3.0, 20.0, 35.0, 3.0, 10.0, 35.0, 3.0f32,
    ];
    let indices = [0, 1, 2, 0, 2, 3u32];
    let meshes = scene.meshes();
    let id = meshes
        .add(&context, &positions, None, 3, &indices)
        .expect("mesh");
    meshes
        .set(id, &Mat4::IDENTITY.to_cols_array(), [0.0, 0.0, 1.0, 1.0], 0)
        .expect("placed");
    let with_slab = count(&render(&context, &mut scene));
    let without = count(&render(
        &context,
        &mut tower(&context, all(moves), &palette()),
    ));
    assert!(
        with_slab.blue > 100,
        "the slab is drawn ({} blue pixels)",
        with_slab.blue
    );
    assert!(
        with_slab.red > 0 && with_slab.red < without.red,
        "and hides the beads under it ({} of {} red)",
        with_slab.red,
        without.red
    );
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
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(pixels)
        .unwrap();
}
