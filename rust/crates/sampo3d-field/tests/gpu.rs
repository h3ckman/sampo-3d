// SPDX-License-Identifier: MPL-2.0
//! The GPU decoder matches the CPU reference. Each test runs where a GPU adapter exists and
//! says why it skipped where none does (Linux CI).
#![cfg(feature = "gpu")]

mod common;

use common::Noise;
use sampo3d_field::{DecodeOptions, FieldGrid, GpuDecoder, Precision, decode};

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
        let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(20)).unwrap();
        let on_gpu = gpu
            .decode(&triplane, &decoder, &DecodeOptions::resolution(20))
            .unwrap();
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
    assert!(gpu.supports_half());
    let mut noise = Noise::new(11);
    let triplane = common::random_triplane(&mut noise, 40, 64, 1.0);
    let decoder = common::random_decoder(&mut noise, 120, 64, 9);
    let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(20)).unwrap();
    let on_gpu = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(20))
        .unwrap();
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
    let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(160)).unwrap();
    let on_gpu = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(160))
        .unwrap();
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
    let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(17)).unwrap();
    let on_gpu = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(17))
        .unwrap();
    assert!(worst(&cpu, &on_gpu) < F32_TOLERANCE);
}

#[test]
fn a_gpu_decoded_sphere_meshes_closed() {
    let Some(gpu) = gpu(Precision::Automatic) else {
        return;
    };
    let (triplane, decoder) = common::sphere(0.5, 64);
    let mesh = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(48))
        .unwrap()
        .mesh()
        .unwrap();
    assert!(mesh.is_watertight());
    let expected = 4.0 / 3.0 * std::f64::consts::PI * 0.125;
    assert!((mesh.signed_volume() - expected).abs() / expected < 0.02);
}

/// A device whose storage buffers hold at most `bytes`, as a small GPU's would.
fn small_gpu(bytes: u64) -> Option<GpuDecoder> {
    pollster::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = match instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
        {
            Ok(adapter) => adapter,
            Err(e) => {
                eprintln!("skipped: no usable GPU adapter here ({e})");
                return None;
            }
        };
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: bytes,
            max_buffer_size: bytes,
            ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("small"),
                required_limits: limits,
                ..Default::default()
            })
            .await
            .expect("a device with lower limits");
        Some(GpuDecoder::with_device(device, queue, Precision::F32, "small".into()).unwrap())
    })
}

#[test]
fn small_buffers_force_small_slabs_and_refuse_what_cant_fit() {
    let Some(gpu) = small_gpu(64 * 1024) else {
        return;
    };
    let mut noise = Noise::new(21);
    let triplane = common::random_triplane(&mut noise, 4, 8, 1.0);
    let decoder = common::random_decoder(&mut noise, 12, 16, 2);
    // 64² points a layer is 16 KiB: four layers a slab, sixteen slabs.
    let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(64)).unwrap();
    let on_gpu = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(64))
        .unwrap();
    assert!(worst(&cpu, &on_gpu) < F32_TOLERANCE);
    // 200² points a layer is 160 KiB: not even one fits.
    let error = gpu
        .decode(&triplane, &decoder, &DecodeOptions::resolution(200))
        .unwrap_err();
    assert!(
        matches!(&error, sampo3d_field::FieldError::Gpu(m) if m.contains("more than this GPU's buffers hold")),
        "{error}"
    );
    // A triplane bigger than a buffer.
    let big = common::random_triplane(&mut noise, 40, 64, 1.0);
    let wide = common::random_decoder(&mut noise, 120, 16, 2);
    let error = gpu
        .decode(&big, &wide, &DecodeOptions::resolution(8))
        .unwrap_err();
    assert!(
        matches!(&error, sampo3d_field::FieldError::Gpu(m) if m.contains("the triplane")),
        "{error}"
    );
}

#[test]
fn a_budget_refuses_before_allocating() {
    let Some(gpu) = gpu(Precision::F32) else {
        return;
    };
    let (triplane, decoder) = common::sphere(0.5, 16);
    let peak = gpu.decode_peak_bytes(&triplane, &decoder, 64).unwrap();
    let tight = DecodeOptions {
        memory_budget: Some(peak - 1),
        ..DecodeOptions::resolution(64)
    };
    assert_eq!(
        gpu.decode(&triplane, &decoder, &tight),
        Err(sampo3d_field::FieldError::OverMemoryBudget {
            needed: peak,
            budget: peak - 1
        })
    );
    let enough = DecodeOptions {
        memory_budget: Some(peak),
        ..DecodeOptions::resolution(64)
    };
    assert!(gpu.decode(&triplane, &decoder, &enough).is_ok());
}

#[test]
fn values_too_large_for_16_bits_choose_32() {
    let mut noise = Noise::new(31);
    let triplane = common::random_triplane(&mut noise, 4, 8, 1.0);
    let mut decoder = common::random_decoder(&mut noise, 12, 16, 2);
    decoder.layers[0].bias.as_mut().unwrap()[0] = 1.0e5;
    if let Some(half) = gpu(Precision::F16) {
        let error = half
            .decode(&triplane, &decoder, &DecodeOptions::resolution(8))
            .unwrap_err();
        assert!(
            matches!(&error, sampo3d_field::FieldError::Gpu(m) if m.contains("65504")),
            "{error}"
        );
    }
    let Some(automatic) = gpu(Precision::Automatic) else {
        return;
    };
    assert!(!automatic.uses_half(&triplane, &decoder).unwrap());
    let cpu = decode(&triplane, &decoder, &DecodeOptions::resolution(12)).unwrap();
    let on_gpu = automatic
        .decode(&triplane, &decoder, &DecodeOptions::resolution(12))
        .unwrap();
    assert!(worst(&cpu, &on_gpu) < F32_TOLERANCE);
}
