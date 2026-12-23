// SPDX-License-Identifier: MPL-2.0
//! The host's own memory against the copying path (h3ckman/sampo-3d#94): what reading a model's
//! output in place saves, in time and peak memory.
//!
//! `cargo bench -p sampo3d-bench --bench zero_copy`. The run file goes to `SAMPO3D_BENCH_OUT`
//! (a folder), else `target/bench-runs/`, as `zero-copy.run.json`. Each case runs in a child
//! process of its own, so its peak memory (`ru_maxrss`) is its own.
//!
//! - **A triplane** of TripoSR's shape (3 × 40 × 64 × 64 floats, 1.9 MB), decoded on the GPU at
//!   256³ with a decoder of TripoSR's shape. On Apple platforms the host's numbers sit in a
//!   shared Metal buffer, as Core ML's output would: copied into a `Vec` and uploaded (today's
//!   path inside Sampo3D), or bound in place.
//! - **A 256³ grid** (67 MB in f32, 34 MB in f16), a sphere's signed distance, meshed: copied
//!   into an owned grid (f16 widened, as reading a file does), or read in place.
//!
//! Swift's own copies on the copying path (an `MLMultiArray` into `[Float]`, then into UniFFI's
//! buffer) aren't in these numbers: each is one more copy of the input's size.
//!
//! Measured only: no fixes.

use std::time::Instant;

use sampo3d_bench::run;
use sampo3d_field::{F16Bits, FieldGrid, FieldGridView, Inside, Samples};
use serde_json::{Value, json};

const VERSION: u32 = 1;
const WARM: usize = 5;
const GRID: usize = 256;

fn seconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64()
}

/// A sphere's signed distance on an n³ grid over −1..1, z fastest, in sixteenths (so halves
/// hold it exactly), one sample at a time.
fn sphere(n: usize) -> impl Iterator<Item = f32> {
    let at = move |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
    (0..n * n * n).map(move |index| {
        let (i, j, k) = (index / (n * n), index / n % n, index % n);
        let d = (at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.7;
        (d * 16.0).round() / 16.0
    })
}

/// `v`, a multiple of 2⁻⁴ in −2..2, as the half it is exactly.
fn half(v: f32) -> F16Bits {
    if v == 0.0 {
        return F16Bits(0);
    }
    let bits = v.to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    F16Bits(
        ((bits >> 16) & 0x8000) as u16 | ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16,
    )
}

/// Times `f` once cold, then `WARM` times: the cold time, the warm times, and the last result.
fn time<T>(mut f: impl FnMut() -> T) -> (f64, Vec<f64>) {
    let start = Instant::now();
    std::hint::black_box(f());
    let cold = seconds(start);
    let warm = (0..WARM)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(f());
            seconds(start)
        })
        .collect();
    (cold, warm)
}

/// One grid case: the host's samples, then meshed by `path`.
fn grid_case(path: &str) -> Value {
    // Only the host's copy in the type the case reads, so the other doesn't count in the peak.
    let (floats, halves): (Vec<f32>, Vec<F16Bits>) = if path.contains("f16") {
        (Vec::new(), sphere(GRID).map(half).collect())
    } else {
        (sphere(GRID).collect(), Vec::new())
    };
    let (host_bytes, timed) = match path {
        "grid-f32-copied" => (
            floats.len() * 4,
            time(|| {
                let owned = FieldGrid::new(
                    [GRID; 3],
                    [-1.0; 3],
                    [1.0; 3],
                    floats.to_vec(),
                    0.0,
                    Inside::Less,
                )
                .unwrap();
                owned.mesh().unwrap()
            }),
        ),
        "grid-f32-in-place" => (
            floats.len() * 4,
            time(|| {
                FieldGridView::new(
                    [GRID; 3],
                    [-1.0; 3],
                    [1.0; 3],
                    Samples::F32(&floats),
                    0.0,
                    Inside::Less,
                )
                .unwrap()
                .mesh()
                .unwrap()
            }),
        ),
        "grid-f16-copied" => (
            halves.len() * 2,
            time(|| {
                let widened: Vec<f32> = halves.iter().map(|h| h.to_f32()).collect();
                let owned =
                    FieldGrid::new([GRID; 3], [-1.0; 3], [1.0; 3], widened, 0.0, Inside::Less)
                        .unwrap();
                owned.mesh().unwrap()
            }),
        ),
        "grid-f16-in-place" => (
            halves.len() * 2,
            time(|| {
                FieldGridView::new(
                    [GRID; 3],
                    [-1.0; 3],
                    [1.0; 3],
                    Samples::F16(&halves),
                    0.0,
                    Inside::Less,
                )
                .unwrap()
                .mesh()
                .unwrap()
            }),
        ),
        other => panic!("no case {other}"),
    };
    json!({ "hostBytes": host_bytes, "cold": timed.0, "warm": timed.1, "peakBytes": run::peak_memory_bytes() })
}

#[cfg(target_vendor = "apple")]
mod triplane {
    use super::*;
    use objc2_metal::{MTLBuffer, MTLDevice, MTLResourceOptions};
    use sampo3d_field::{
        Activation, ByteOffset, DecodeOptions, Decoder, DensityActivation, ElementCount,
        FeatureReduction, GpuDecoder, Layer, Meshing, MetalSamples, PlaneAxes, Precision,
        SampleType, Triplane, TriplaneView,
    };
    use wgpu::hal::api::Metal;

    /// Uniform in −1..1, a fixed sequence.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    /// TripoSR's decoder shape (120 → 64 × 9 → 4), random weights with Kaiming-uniform's spread.
    fn decoder(noise: &mut Noise) -> Decoder {
        let mut layers = Vec::new();
        let mut width = 120;
        for n in 0..=9 {
            let outputs = if n == 9 { 4 } else { 64 };
            let bound = (6.0 / width as f32).sqrt();
            layers.push(Layer {
                inputs: width,
                outputs,
                weight: (0..outputs * width).map(|_| noise.next() * bound).collect(),
                bias: Some((0..outputs).map(|_| noise.next() * 0.1).collect()),
                activation: if n == 9 {
                    Activation::None
                } else {
                    Activation::Silu
                },
            });
            width = outputs;
        }
        Decoder {
            reduction: FeatureReduction::Concat,
            layers,
            density_output: 0,
            color_outputs: [1, 2, 3],
            density_bias: -1.0,
            density_activation: DensityActivation::Exp,
            color_sigmoid: true,
            radius: 0.87,
            meshing: Meshing {
                iso_level: Some(1.0),
                resolution: Some(256),
            },
        }
    }

    pub fn case(path: &str) -> Value {
        let (device, queue) = pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .unwrap();
            let supported = adapter.limits();
            adapter
                .request_device(&wgpu::DeviceDescriptor {
                    required_features: adapter.features() & wgpu::Features::SHADER_F16,
                    required_limits: wgpu::Limits {
                        max_storage_buffer_binding_size: supported.max_storage_buffer_binding_size,
                        max_buffer_size: supported.max_buffer_size,
                        ..wgpu::Limits::downlevel_defaults()
                            .using_resolution(supported.clone())
                            .using_alignment(supported.clone())
                    },
                    ..Default::default()
                })
                .await
                .unwrap()
        });
        let mut noise = Noise(7);
        let count = 3 * 40 * 64 * 64;
        let numbers: Vec<f32> = (0..count).map(|_| noise.next()).collect();
        let decoder = decoder(&mut noise);
        // The host's buffer, as Core ML's output would sit in it.
        // SAFETY: only the device's handle is read.
        let hal = unsafe { device.as_hal::<Metal>() }.unwrap();
        let host = hal
            .raw_device()
            .newBufferWithLength_options(count * 4, MTLResourceOptions::StorageModeShared)
            .unwrap();
        // SAFETY: a new shared buffer of exactly these bytes, held by nothing else.
        unsafe {
            std::ptr::copy_nonoverlapping(numbers.as_ptr(), host.contents().as_ptr().cast(), count);
        }
        drop(hal);
        drop(numbers);
        let gpu =
            GpuDecoder::with_device(device, queue, Precision::Automatic, "bench".into()).unwrap();
        let options = DecodeOptions::resolution(256);
        // SAFETY: nothing writes the host's buffer while it's borrowed.
        let metal = unsafe {
            MetalSamples::new(&host, ByteOffset(0), SampleType::F32, ElementCount(count))
        }
        .unwrap();
        let timed = match path {
            "triplane-copied" => time(|| {
                let owned = Triplane::new(
                    40,
                    64,
                    64,
                    metal.samples().to_f32().into_owned(),
                    PlaneAxes::TRIPOSR,
                    0.87,
                )
                .unwrap();
                gpu.decode(&owned, &decoder, &options).unwrap()
            }),
            "triplane-in-place" => time(|| {
                let view =
                    TriplaneView::with_metal_buffer(40, 64, 64, metal, PlaneAxes::TRIPOSR, 0.87)
                        .unwrap();
                gpu.decode(view, &decoder, &options).unwrap()
            }),
            other => panic!("no case {other}"),
        };
        json!({ "hostBytes": count * 4, "cold": timed.0, "warm": timed.1, "peakBytes": run::peak_memory_bytes() })
    }
}

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    if let Some(path) = args.first() {
        let result = if path.starts_with("grid") {
            grid_case(path)
        } else {
            #[cfg(target_vendor = "apple")]
            {
                triplane::case(path)
            }
            #[cfg(not(target_vendor = "apple"))]
            {
                panic!("{path} needs Metal")
            }
        };
        println!("{result}");
        return;
    }
    let mut cases = vec![
        "grid-f32-copied",
        "grid-f32-in-place",
        "grid-f16-copied",
        "grid-f16-in-place",
    ];
    if cfg!(target_vendor = "apple") {
        cases.splice(0..0, ["triplane-copied", "triplane-in-place"]);
    }
    eprintln!(
        "{:<20} {:>12} {:>10} {:>10} {:>12}",
        "case", "host MB", "cold s", "median s", "peak MB"
    );
    let mut benchmarks = Vec::new();
    for path in cases {
        let r = run::in_child(&[path.to_owned()]);
        let warm: Vec<f64> = serde_json::from_value(r["warm"].clone()).unwrap();
        let median = sampo3d_bench::stats::quantile_of(&warm, 0.5);
        let mb = |key: &str| r[key].as_f64().unwrap() / 1e6;
        eprintln!(
            "{path:<20} {:>12.1} {:>10.3} {:>10.3} {:>12.1}",
            mb("hostBytes"),
            r["cold"].as_f64().unwrap(),
            median,
            mb("peakBytes")
        );
        benchmarks.push(run::benchmark(
            &format!("zero-copy.{path}"),
            VERSION,
            &[("seconds", r["cold"].as_f64().unwrap())],
            &[("seconds", warm)],
            json!({ "hostBytes": r["hostBytes"], "peakBytesAtLeast": r["peakBytes"], "grid": GRID }),
        ));
    }
    let file = run::run_file("cargo-bench", benchmarks);
    let folder = std::env::var_os("SAMPO3D_BENCH_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/bench-runs")
        });
    std::fs::create_dir_all(&folder).expect("the run folder");
    let path = folder.join("zero-copy.run.json");
    std::fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).expect("the run file");
    eprintln!("{}", path.display());
}
