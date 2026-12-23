// SPDX-License-Identifier: MPL-2.0
//! The G-code layer's preview benchmark, offscreen: first frame, scrubbing a layer a frame,
//! orbiting with every layer showing, and GPU memory, on a plate of towers. Each frame is
//! waited for, so a frame's time is its CPU and GPU time together. SlicerKit's GCodeKitUI
//! runs the same measures against its Metal renderer (D-56's gate).
//!
//! Off by default: `VKR_GCODE_BENCHMARK=1280000` draws about that many moves, and
//! `VKR_BENCHMARK_RESULTS=<folder>` keeps a JSON result.

use std::time::{Duration, Instant};

use glam::Vec3;
use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use sampo3d_render::layers::GCodeLayer;
use sampo3d_render::layers::gcode::{GCodeState, Palette, Segment, coloring, kind};
use sampo3d_render::{Context, FrameInput, Scene, Target};

/// A square drawable about the size of a phone's, as GCodeKitUI's benchmark uses.
const SIZE: u32 = 1800;
const FRAMES: usize = 60;

/// Towers of 20 mm squares with a diagonal of infill, 0.2 mm layers, on a 250 mm bed: about
/// `moves` moves, and the layers' first moves.
fn plate(moves: usize) -> (Vec<f32>, Vec<Segment>, Vec<u32>) {
    let towers = 16usize;
    let per_layer = towers * 6;
    let layers = moves.div_ceil(per_layer).max(1);
    let mut points = vec![0.0f32, 0.0, 0.0];
    let mut segments = Vec::with_capacity(layers * per_layer);
    let mut starts = Vec::with_capacity(layers);
    for layer in 0..layers {
        starts.push(segments.len() as u32);
        let z = 0.2 * (layer + 1) as f32;
        for tower in 0..towers {
            let (x, y) = (
                20.0 + 50.0 * (tower % 4) as f32,
                20.0 + 50.0 * (tower / 4) as f32,
            );
            let mut to = |px: f32, py: f32, segment: Segment| {
                points.extend_from_slice(&[px, py, z]);
                segments.push(segment);
            };
            to(x, y, Segment::new(kind::TRAVEL, 0, 0, 0, 0.0, 0.0, 150.0));
            for (px, py) in [(x + 20.0, y), (x + 20.0, y + 20.0), (x, y + 20.0), (x, y)] {
                to(
                    px,
                    py,
                    Segment::new(kind::EXTRUSION, 1, 0, 0, 0.45, 0.2, 30.0),
                );
            }
            to(
                x + 20.0,
                y + 20.0,
                Segment::new(kind::EXTRUSION, 2, 0, 255, 0.5, 0.2, 100.0),
            );
        }
    }
    (points, segments, starts)
}

fn frame(yaw: f32) -> FrameInput {
    let target = Vec3::new(105.0, 105.0, 10.0);
    let eye = target + Vec3::new(yaw.sin() * 0.8, -yaw.cos() * 0.8, 0.6).normalize() * 320.0;
    let view = look_at_mat4(eye, target, Vec3::Z);
    let projection = perspective(40f32.to_radians(), 1.0, 1.0, 2000.0);
    FrameInput {
        view: view.to_cols_array(),
        projection: projection.to_cols_array(),
        background: [0.02, 0.02, 0.025, 1.0],
    }
}

fn median(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1000.0
}

fn p95(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[(times.len() * 95 / 100).min(times.len() - 1)].as_secs_f64() * 1000.0
}

#[test]
fn gcode_preview_benchmark() {
    let Some(moves) = std::env::var("VKR_GCODE_BENCHMARK")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    else {
        eprintln!("off: set VKR_GCODE_BENCHMARK to a move count");
        return;
    };
    let context = match Context::new_blocking(None) {
        Ok(c) => c,
        Err(e) => panic!("the benchmark needs a GPU: {e}"),
    };
    let (points, segments, starts) = plate(moves);
    let mut palette = Palette::default();
    palette.features[1] = [0.9, 0.3, 0.1, 1.0];
    palette.features[2] = [0.2, 0.6, 0.9, 1.0];
    let all = GCodeState {
        move_count: segments.len() as u32,
        coloring: coloring::FEATURE,
        ..Default::default()
    };

    let first_start = Instant::now();
    let mut layer = GCodeLayer::new(&context, &points, &segments, &[]).expect("layer");
    layer.set(&all, &palette).expect("state");
    let mut scene = Scene::new();
    let id = scene.add_layer(Box::new(layer));
    let mut target = Target::offscreen(&context, SIZE, SIZE).expect("target");
    target
        .draw(&context, &mut scene, &frame(0.6))
        .expect("draw");
    context.wait_idle().expect("idle");
    let first = first_start.elapsed();

    let mut scrub = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let end = starts[(i * starts.len() / FRAMES).min(starts.len() - 1)].max(1);
        let state = GCodeState {
            move_count: end,
            marker: [105.0, 105.0, 1.0, 4.0],
            ..all
        };
        let started = Instant::now();
        scene
            .layer_mut::<GCodeLayer>(id)
            .unwrap()
            .set(&state, &palette)
            .expect("scrub");
        target
            .draw(&context, &mut scene, &frame(0.6))
            .expect("draw");
        context.wait_idle().expect("idle");
        scrub.push(started.elapsed());
    }
    scene
        .layer_mut::<GCodeLayer>(id)
        .unwrap()
        .set(&all, &palette)
        .expect("all");
    let mut orbit = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let started = Instant::now();
        target
            .draw(&context, &mut scene, &frame(0.6 + i as f32 * 0.05))
            .expect("draw");
        context.wait_idle().expect("idle");
        orbit.push(started.elapsed());
    }

    let result = format!(
        concat!(
            "{{\"renderer\": \"sampo3d-render\", \"device\": {:?}, \"moves\": {}, \"pixels\": {}, ",
            "\"firstFrameMilliseconds\": {:.2}, \"scrubMedianMilliseconds\": {:.2}, \"scrubP95Milliseconds\": {:.2}, ",
            "\"orbitMedianMilliseconds\": {:.2}, \"orbitP95Milliseconds\": {:.2}, \"gpuBytes\": {}}}"
        ),
        context.adapter_description(),
        segments.len(),
        SIZE * SIZE,
        first.as_secs_f64() * 1000.0,
        median(scrub.clone()),
        p95(scrub),
        median(orbit.clone()),
        p95(orbit),
        scene.gpu_bytes(),
    );
    println!("BENCHMARK gcode {result}");
    if let Ok(folder) = std::env::var("VKR_BENCHMARK_RESULTS") {
        std::fs::create_dir_all(&folder).expect("results folder");
        std::fs::write(
            format!("{folder}/gcode-preview-{}.json", segments.len()),
            result + "\n",
        )
        .expect("result");
    }
}
