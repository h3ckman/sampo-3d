// SPDX-License-Identifier: MPL-2.0
//! The renderer benchmark (h3ckman/sampo-3d#108): what wgpu's memory counters cost, and the
//! most GPU memory the work holds.
//!
//! `cargo bench -p sampo3d-bench --bench render` times the renderer as built without the
//! counters; `cargo bench -p sampo3d-bench --bench render --features
//! sampo3d-render/memory-counters` with them. The run file goes to `SAMPO3D_BENCH_OUT` (a
//! folder), else `target/bench-runs/`, as `render.run.json`.
//!
//! On one device, offscreen at 1024 × 1024 (no surface, no vsync), three parts:
//! - **buffers:** 1,000 buffers of 64 KiB created, then released, in each of `BATCHES` batches;
//!   a sample is one batch's time per buffer, in seconds, its release included (an empty
//!   submission after the drop, since wgpu frees dropped resources when the queue submits);
//! - **textures:** 100 textures of 512 × 512 RGBA8 created, then released, the same way;
//! - **frames:** a UV sphere of 100,352 triangles that the bench makes itself, drawn `FRAMES`
//!   times; a sample is one frame, drawn and waited for, in seconds.
//!
//! Each benchmark's `gpuMemoryPeak` measure is the largest `buffers + textures` the counters
//! read after each frame and after each batch of creations, in bytes, taken outside the timed
//! spans; null when the renderer is built without the counters (`inputs.memoryCounters`).
//! The load average is read when the run starts (`environment.loadAverage`) and when it ends
//! (`environment.loadAverageAtEnd`).
//!
//! Without a GPU it prints "no GPU, skipped" and writes nothing.

use std::time::Instant;

use glam::Vec3;
use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use sampo3d_bench::run;
use sampo3d_render::{Context, Error, FrameInput, Scene, Target};
use serde_json::{Value, json};

const VERSION: u32 = 1;
const SIZE: u32 = 1024;
const BUFFERS: usize = 1_000;
const BUFFER_BYTES: u64 = 64 * 1024;
const TEXTURES: usize = 100;
const TEXTURE_SIDE: u32 = 512;
const BATCHES: usize = 30;
const WARM_FRAMES: usize = 10;
const FRAMES: usize = 300;
/// Rings and segments of the sphere: 2 × 224 × 224 = 100,352 triangles.
const RINGS: u32 = 224;
const RADIUS: f32 = 50.0;

/// The most GPU memory seen, when the renderer counts it.
struct Peak {
    counted: bool,
    bytes: u64,
}

impl Peak {
    fn new(context: &Context) -> Peak {
        match context.gpu_memory() {
            Ok(_) => Peak {
                counted: true,
                bytes: 0,
            },
            Err(Error::Unavailable(_)) => Peak {
                counted: false,
                bytes: 0,
            },
            Err(e) => panic!("the counters can't be read: {e}"),
        }
    }

    fn read(&mut self, context: &Context) {
        if self.counted {
            let memory = context.gpu_memory().expect("the counters read");
            self.bytes = self.bytes.max(memory.buffers + memory.textures);
        }
    }

    fn measure(&self) -> Value {
        if self.counted {
            json!(self.bytes)
        } else {
            Value::Null
        }
    }
}

/// A UV sphere: (`RINGS` + 1)² vertices and 2 × `RINGS`² triangles.
fn sphere() -> (Vec<f32>, Vec<u32>) {
    let mut positions = Vec::new();
    for ring in 0..=RINGS {
        let theta = std::f32::consts::PI * ring as f32 / RINGS as f32;
        for segment in 0..=RINGS {
            let phi = std::f32::consts::TAU * segment as f32 / RINGS as f32;
            positions.extend_from_slice(&[
                RADIUS * theta.sin() * phi.cos(),
                RADIUS * theta.sin() * phi.sin(),
                RADIUS * theta.cos(),
            ]);
        }
    }
    let mut indices = Vec::new();
    let row = RINGS + 1;
    for ring in 0..RINGS {
        for segment in 0..RINGS {
            let a = ring * row + segment;
            let b = a + row;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (positions, indices)
}

/// Each batch's time per creation and release: `make` creates one resource.
fn batches<T>(
    context: &Context,
    peak: &mut Peak,
    count: usize,
    mut make: impl FnMut() -> T,
) -> Vec<f64> {
    (0..BATCHES)
        .map(|_| {
            let start = Instant::now();
            let made: Vec<T> = (0..count).map(|_| make()).collect();
            let created = start.elapsed();
            peak.read(context);
            let start = Instant::now();
            drop(made);
            // wgpu frees dropped resources when the queue next submits.
            context.queue().submit([]);
            context.wait_idle().expect("the GPU idles");
            (created + start.elapsed()).as_secs_f64() / count as f64
        })
        .collect()
}

fn main() {
    let load_at_start = run::load_average();
    let context = match Context::new_blocking(None) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("no GPU, skipped: {e}");
            return;
        }
    };
    let device = context.device();
    let counters = Peak::new(&context).counted;
    let mut benchmarks = Vec::new();

    let mut peak = Peak::new(&context);
    let samples = batches(&context, &mut peak, BUFFERS, || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench"),
            size: BUFFER_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    benchmarks.push(run::benchmark(
        &format!("render.buffers/createRelease[bytes={BUFFER_BYTES},count={BUFFERS}]"),
        VERSION,
        &[],
        &[("wallClock", samples)],
        json!({ "gpuMemoryPeak": peak.measure() }),
    ));

    let mut peak = Peak::new(&context);
    let samples = batches(&context, &mut peak, TEXTURES, || {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bench"),
            size: wgpu::Extent3d {
                width: TEXTURE_SIDE,
                height: TEXTURE_SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    });
    benchmarks.push(run::benchmark(
        &format!(
            "render.textures/createRelease[side={TEXTURE_SIDE},format=rgba8,count={TEXTURES}]"
        ),
        VERSION,
        &[],
        &[("wallClock", samples)],
        json!({ "gpuMemoryPeak": peak.measure() }),
    ));

    let mut peak = Peak::new(&context);
    let (positions, indices) = sphere();
    let mut scene = Scene::new();
    scene
        .meshes()
        .add(&context, &positions, None, 3, &indices)
        .expect("the sphere uploads");
    let mut target = Target::offscreen(&context, SIZE, SIZE).expect("an offscreen target");
    let view = look_at_mat4(Vec3::new(0.0, -160.0, 90.0), Vec3::ZERO, Vec3::Z);
    let projection = perspective(40f32.to_radians(), 1.0, 1.0, 1000.0);
    let frame = FrameInput {
        view: view.to_cols_array(),
        projection: projection.to_cols_array(),
        background: [0.95, 0.95, 0.96, 1.0],
    };
    let mut draw = || {
        target
            .draw(&context, &mut scene, &frame)
            .expect("the scene draws");
        context.wait_idle().expect("the GPU idles");
    };
    for _ in 0..WARM_FRAMES {
        draw();
    }
    let samples: Vec<f64> = (0..FRAMES)
        .map(|_| {
            let start = Instant::now();
            draw();
            let elapsed = start.elapsed().as_secs_f64();
            peak.read(&context);
            elapsed
        })
        .collect();
    benchmarks.push(run::benchmark(
        &format!("render.frame[triangles={},size={SIZE}]", indices.len() / 3),
        VERSION,
        &[],
        &[("wallClock", samples)],
        json!({ "gpuMemoryPeak": peak.measure() }),
    ));

    let mut file = run::run_file("cargo-bench", benchmarks);
    file["environment"]["renderer"] = json!(context.adapter_description());
    file["environment"]["loadAverage"] = load_at_start;
    file["environment"]["loadAverageAtEnd"] = run::load_average();
    file["inputs"] = json!({
        "memoryCounters": counters,
        "batches": BATCHES,
        "warmFrames": WARM_FRAMES,
        "frames": FRAMES,
    });
    let folder = std::env::var_os("SAMPO3D_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-runs")
        });
    std::fs::create_dir_all(&folder).expect("the output folder");
    let path = folder.join("render.run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).expect("the run file");
    eprintln!("run file: {}", path.display());
}
