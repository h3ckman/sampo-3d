// SPDX-License-Identifier: MPL-2.0
//! The GPU decoder matches the CPU reference. Each test runs where a GPU adapter exists and
//! says why it skipped where none does (Linux CI).
#![cfg(feature = "gpu")]

mod common;

use common::Noise;
use sampo3d_field::{FieldGrid, GpuDecoder, Precision, decode};

/// The GPU at `precision`, or `None` with the reason printed.
fn gpu(precision: Precision) -> Option<GpuDecoder> {
    match GpuDecoder::new(precision) {
        Ok(gpu) => Some(gpu),
        Err(e) => {
            eprintln!("skipped: no usable GPU adapter here ({e})");
            None
        }
    }
}

/// The largest difference, relative to max(|cpu|, 1), between two grids of one shape.
fn worst(cpu: &FieldGrid, gpu: &FieldGrid) -> f32 {
    assert_eq!(cpu.shape(), gpu.shape());
    assert_eq!(cpu.min(), gpu.min());
    cpu.values()
        .iter()
        .zip(gpu.values())
        .map(|(a, b)| (a - b).abs() / a.abs().max(1.0))
        .fold(0.0, f32::max)
}

/// 32-bit: within 1e-5 of the reference, relative (to 1 where the density is under 1).
const F32_TOLERANCE: f32 = 1e-5;
/// 16-bit storage with 32-bit sums: within 1e-3.
const F16_TOLERANCE: f32 = 1e-3;

#[test]
fn triposr_shaped_random_decoders_match_the_cpu() {
    let Some(gpu) = gpu(Precision::F32) else {
        return;
    };
    for seed in [1, 2, 3] {
        let mut noise = Noise::new(seed);
        // TripoSR's shapes: 40 channels of 64², 120 → 64 × 9 → 4.
        let triplane = common::random_triplane(&mut noise, 40, 64, 1.0);
        let decoder = common::random_decoder(&mut noise, 120, 64, 9);
        let cpu = decode(&triplane, &decoder, 20, None).unwrap();
        let on_gpu = gpu.decode(&triplane, &decoder, 20, None).unwrap();
        let error = worst(&cpu, &on_gpu);
        eprintln!("32-bit, seed {seed}: worst {error:e} on {}", gpu.adapter());
        assert!(
            error < F32_TOLERANCE,
            "seed {seed}: {error} on {}",
            gpu.adapter()
        );
    }
}

#[test]
fn half_precision_stays_close() {
    let Some(gpu) = gpu(Precision::F16) else {
        return;
    };
    assert!(gpu.is_half());
    let mut noise = Noise::new(11);
    let triplane = common::random_triplane(&mut noise, 40, 64, 1.0);
    let decoder = common::random_decoder(&mut noise, 120, 64, 9);
    let cpu = decode(&triplane, &decoder, 20, None).unwrap();
    let on_gpu = gpu.decode(&triplane, &decoder, 20, None).unwrap();
    let error = worst(&cpu, &on_gpu);
    eprintln!("16-bit: worst {error:e} on {}", gpu.adapter());
    assert!(error < F16_TOLERANCE, "{error} on {}", gpu.adapter());
}

#[test]
fn grids_bigger_than_a_slab_match() {
    // 160² points a layer: two slabs.
    let Some(gpu) = gpu(Precision::F32) else {
        return;
    };
    let mut noise = Noise::new(5);
    let triplane = common::random_triplane(&mut noise, 2, 8, 1.0);
    let decoder = common::random_decoder(&mut noise, 6, 8, 2);
    let cpu = decode(&triplane, &decoder, 160, None).unwrap();
    let on_gpu = gpu.decode(&triplane, &decoder, 160, None).unwrap();
    assert!(worst(&cpu, &on_gpu) < F32_TOLERANCE);
}

#[test]
fn a_mean_reduction_matches() {
    let Some(gpu) = gpu(Precision::F32) else {
        return;
    };
    let mut noise = Noise::new(9);
    let triplane = common::random_triplane(&mut noise, 4, 16, 1.0);
    let mut decoder = common::random_decoder(&mut noise, 4, 16, 2);
    decoder.reduction = sampo3d_field::FeatureReduction::Mean;
    decoder.layers[1].bias = None;
    let cpu = decode(&triplane, &decoder, 17, None).unwrap();
    let on_gpu = gpu.decode(&triplane, &decoder, 17, None).unwrap();
    assert!(worst(&cpu, &on_gpu) < F32_TOLERANCE);
}

#[test]
fn a_gpu_decoded_sphere_meshes_closed() {
    let Some(gpu) = gpu(Precision::Automatic) else {
        return;
    };
    let (triplane, decoder) = common::sphere(0.5, 64);
    let mesh = gpu
        .decode(&triplane, &decoder, 48, None)
        .unwrap()
        .mesh()
        .unwrap();
    assert!(mesh.is_watertight());
    let expected = 4.0 / 3.0 * std::f64::consts::PI * 0.125;
    assert!((mesh.signed_volume() - expected).abs() / expected < 0.02);
}
