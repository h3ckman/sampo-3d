// SPDX-License-Identifier: MPL-2.0
//! Timings for h3ckman/sampo-3d#72's report: `cargo run --release -p sampo3d-field --example
//! timings -- <cpu|gpu|gpu16> <resolution>`. Run each under `/usr/bin/time -l` for its peak
//! memory.
//!
//! The decode runs a TripoSR-shaped decoder (40 channels of 64², 120 → 64 × 9 → 4) with random
//! weights: the same work as the real one. Random weights make a noisy field, so the meshing
//! and printable chain run on an object-like field at the same resolution instead (a ring on a
//! ball, about the size TripoSR fills).

use std::time::Instant;

use sampo3d_field::{
    Activation, DecodeOptions, Decoder, DensityActivation, FeatureReduction, FieldGrid, GpuDecoder,
    Inside, Layer, Meshing, PlaneAxes, Precision, PrintOptions, Triplane, decode, printable,
};

fn noise(seed: &mut u64) -> f32 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
}

fn triposr_shaped(seed: &mut u64) -> (Triplane, Decoder) {
    let values = (0..3 * 40 * 64 * 64).map(|_| noise(seed)).collect();
    let triplane = Triplane::new(40, 64, 64, values, PlaneAxes::TRIPOSR, 0.87).unwrap();
    let mut layers = Vec::new();
    let mut width = 120;
    for n in 0..10 {
        let outputs = if n == 9 { 4 } else { 64 };
        let bound = (6.0 / width as f32).sqrt();
        layers.push(Layer {
            inputs: width,
            outputs,
            weight: (0..outputs * width).map(|_| noise(seed) * bound).collect(),
            bias: Some((0..outputs).map(|_| noise(seed) * 0.1).collect()),
            activation: if n == 9 {
                Activation::None
            } else {
                Activation::Silu
            },
        });
        width = outputs;
    }
    let decoder = Decoder {
        reduction: FeatureReduction::Concat,
        layers,
        density_output: 0,
        color_outputs: [1, 2, 3],
        density_bias: -1.0,
        density_activation: DensityActivation::Exp,
        color_sigmoid: true,
        radius: 0.87,
        meshing: Meshing {
            iso_level: Some(25.0),
            resolution: Some(256),
        },
    };
    (triplane, decoder)
}

fn object(n: usize) -> FieldGrid {
    let at = |i: usize| -0.87 + 1.74 * i as f64 / (n - 1) as f64;
    let mut values = Vec::with_capacity(n * n * n);
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let (x, y, z) = (at(i), at(j), at(k));
                let ball = (x * x + y * y + (z + 0.2).powi(2)).sqrt() - 0.4;
                let ring =
                    (((x * x + y * y).sqrt() - 0.45).powi(2) + (z - 0.3).powi(2)).sqrt() - 0.12;
                values.push(ball.min(ring) as f32);
            }
        }
    }
    FieldGrid::new([n; 3], [-0.87; 3], [0.87; 3], values, 0.0, Inside::Less).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (which, n) = match (args.get(1), args.get(2).and_then(|n| n.parse().ok())) {
        (Some(w), Some(n)) => (w.as_str(), n),
        _ => {
            eprintln!("usage: timings <cpu|gpu|gpu16> <resolution>");
            std::process::exit(2);
        }
    };
    let mut seed = 42;
    let (triplane, decoder) = triposr_shaped(&mut seed);
    let start = Instant::now();
    let (label, grid) = match which {
        "cpu" => (
            "CPU reference",
            decode(&triplane, &decoder, &DecodeOptions::resolution(n)).unwrap(),
        ),
        "gpu" | "gpu16" => {
            let precision = if which == "gpu" {
                Precision::F32
            } else {
                Precision::F16
            };
            let gpu = GpuDecoder::new(precision).unwrap();
            let opened = start.elapsed();
            let begin = Instant::now();
            let grid = gpu
                .decode(&triplane, &decoder, &DecodeOptions::resolution(n))
                .unwrap();
            println!(
                "GPU {} ({}): opened in {:.0} ms",
                gpu.adapter(),
                if gpu.supports_half() {
                    "16-bit"
                } else {
                    "32-bit"
                },
                opened.as_secs_f64() * 1e3
            );
            println!("decode {n}³: {:.0} ms", begin.elapsed().as_secs_f64() * 1e3);
            ("GPU", grid)
        }
        other => {
            eprintln!("unknown decoder {other}");
            std::process::exit(2);
        }
    };
    if which == "cpu" {
        println!(
            "{label} decode {n}³: {:.0} ms",
            start.elapsed().as_secs_f64() * 1e3
        );
    }
    std::hint::black_box(grid);
    let field = object(n);
    let begin = Instant::now();
    let mesh = field.mesh().unwrap();
    println!(
        "extract {n}³: {:.0} ms, {} triangles, watertight {}",
        begin.elapsed().as_secs_f64() * 1e3,
        mesh.triangle_count(),
        mesh.is_watertight()
    );
    let begin = Instant::now();
    let (_, report) = printable(&mesh, &PrintOptions::height(80.0)).unwrap();
    println!(
        "printable at 80 mm: {:.0} ms, {} triangles, closed {}, size {:?} mm",
        begin.elapsed().as_secs_f64() * 1e3,
        report.triangle_count,
        report.closed,
        report.bounds.size()
    );
}
