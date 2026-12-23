// SPDX-License-Identifier: MPL-2.0
//! The host's numbers, borrowed (h3ckman/sampo-3d#94): a triplane or grid read in place, 32-bit
//! or 16-bit, gives exactly what the copying path gives, byte for byte; on macOS, so does a
//! triplane bound from the host's Metal buffer. The GPU tests run where a GPU adapter exists and
//! say why they skipped where none does.

mod common;

use common::Noise;
use sampo3d_field::{
    DecodeOptions, F16Bits, FieldGrid, FieldGridView, Inside, PlaneAxes, Samples, Triplane,
    TriplaneView, decode,
};

/// `v` rounded to a multiple of 2⁻¹⁰ in −2..2, and that number as the half it is exactly.
fn half(v: f32) -> (f32, F16Bits) {
    let v = ((v * 1024.0).round() / 1024.0).clamp(-2.0, 2.0);
    if v == 0.0 {
        return (0.0, F16Bits(0));
    }
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    assert!((1..31).contains(&exponent) && bits & 0x1fff == 0, "{v}");
    let h = F16Bits(sign | ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16);
    assert_eq!(h.to_f32(), v);
    (v, h)
}

/// A TripoSR-shaped random triplane in halves, and the same numbers as an owned 32-bit
/// triplane.
fn halves_and_owned(seed: u64, channels: usize, size: usize) -> (Vec<F16Bits>, Triplane) {
    let mut noise = Noise::new(seed);
    let (floats, halves): (Vec<f32>, Vec<F16Bits>) = (0..3 * channels * size * size)
        .map(|_| half(noise.next()))
        .unzip();
    let owned = Triplane::new(channels, size, size, floats, PlaneAxes::TRIPOSR, 0.87).unwrap();
    (halves, owned)
}

fn bits(grid: &FieldGrid) -> Vec<u32> {
    grid.values().iter().map(|v| v.to_bits()).collect()
}

#[test]
fn the_cpu_decodes_a_borrowed_triplane_as_an_owned_one() {
    let (halves, owned) = halves_and_owned(4, 8, 16);
    let decoder = common::random_decoder(&mut Noise::new(5), 24, 32, 2);
    let options = DecodeOptions::resolution(12);
    let from_owned = decode(&owned, &decoder, &options).unwrap();
    let as_floats = TriplaneView::new(
        8,
        16,
        16,
        Samples::F32(owned.values()),
        PlaneAxes::TRIPOSR,
        0.87,
    )
    .unwrap();
    let as_halves =
        TriplaneView::new(8, 16, 16, Samples::F16(&halves), PlaneAxes::TRIPOSR, 0.87).unwrap();
    assert_eq!(
        bits(&decode(as_floats, &decoder, &options).unwrap()),
        bits(&from_owned)
    );
    assert_eq!(
        bits(&decode(as_halves, &decoder, &options).unwrap()),
        bits(&from_owned)
    );
}

#[test]
fn a_borrowed_triplane_is_checked_as_an_owned_one() {
    let numbers = vec![0.0f32; 11];
    let view = TriplaneView::new(1, 2, 2, Samples::F32(&numbers), PlaneAxes::TRIPOSR, 1.0);
    assert!(view.is_err(), "11 numbers for a 3×1×2×2 triplane");
}

#[test]
fn a_borrowed_16_bit_grid_meshes_as_the_same_grid_widened() {
    let n = 18;
    let at = |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
    let mut halves = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                let d = (at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.6;
                halves.push(half(d).1);
            }
        }
    }
    let widened: Vec<f32> = halves.iter().map(|h| h.to_f32()).collect();
    let owned = FieldGrid::new([n; 3], [-1.0; 3], [1.0; 3], widened, 0.0, Inside::Less).unwrap();
    let view = FieldGridView::new(
        [n; 3],
        [-1.0; 3],
        [1.0; 3],
        Samples::F16(&halves),
        0.0,
        Inside::Less,
    )
    .unwrap();
    let (a, b) = (owned.mesh().unwrap(), view.mesh().unwrap());
    assert_eq!(a.triangles, b.triangles);
    let positions = |m: &sampo3d_mesh::Mesh| -> Vec<u32> {
        m.positions.iter().flatten().map(|p| p.to_bits()).collect()
    };
    assert_eq!(positions(&a), positions(&b));
    assert!(
        FieldGridView::new(
            [n; 3],
            [-1.0; 3],
            [1.0; 3],
            Samples::F16(&halves[1..]),
            0.0,
            Inside::Less
        )
        .is_err(),
        "one sample short"
    );
}

#[cfg(feature = "gpu")]
mod gpu {
    use super::*;
    use sampo3d_field::{GpuDecoder, Precision};

    /// A device of our own (with `SHADER_F16` where the adapter has it), as a host's would be.
    pub fn device() -> Option<(wgpu::Device, wgpu::Queue, String)> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .map_err(|e| eprintln!("skipped: no usable GPU adapter here ({e})"))
                .ok()?;
            let supported = adapter.limits();
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("borrowed tests"),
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
                .ok()?;
            Some((device, queue, adapter.get_info().name))
        })
    }

    /// Decodes with `view` and with the owned triplane at both precisions, and checks they're
    /// equal byte for byte.
    pub fn same_as_owned(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        name: &str,
        view: TriplaneView<'_>,
        owned: &Triplane,
    ) {
        let decoder = common::random_decoder(&mut Noise::new(9), 120, 64, 3);
        let options = DecodeOptions::resolution(24);
        for precision in [Precision::F32, Precision::Automatic] {
            let gpu =
                GpuDecoder::with_device(device.clone(), queue.clone(), precision, name.into())
                    .unwrap();
            let from_owned = gpu.decode(owned, &decoder, &options).unwrap();
            let borrowed = gpu.decode(view, &decoder, &options).unwrap();
            assert_eq!(
                bits(&borrowed),
                bits(&from_owned),
                "{precision:?} on {name}"
            );
        }
    }

    #[test]
    fn the_gpu_decodes_a_borrowed_triplane_as_an_owned_one() {
        let Some((device, queue, name)) = device() else {
            return;
        };
        let (halves, owned) = halves_and_owned(6, 40, 64);
        let floats = TriplaneView::new(
            40,
            64,
            64,
            Samples::F32(owned.values()),
            PlaneAxes::TRIPOSR,
            0.87,
        )
        .unwrap();
        same_as_owned(&device, &queue, &name, floats, &owned);
        let as_halves =
            TriplaneView::new(40, 64, 64, Samples::F16(&halves), PlaneAxes::TRIPOSR, 0.87).unwrap();
        same_as_owned(&device, &queue, &name, as_halves, &owned);
    }
}

#[cfg(all(target_vendor = "apple", feature = "gpu"))]
mod metal {
    use super::*;
    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2_metal::{MTLBuffer, MTLDevice, MTLResourceOptions};
    use sampo3d_field::{
        ByteOffset, ElementCount, FieldError, GpuDecoder, MetalSamples, Precision, SampleType,
    };
    use wgpu::hal::api::Metal;

    /// A buffer on `device`'s Metal device in `options`, holding `bytes` at `offset`.
    fn buffer(
        device: &wgpu::Device,
        bytes: &[u8],
        offset: usize,
        options: MTLResourceOptions,
    ) -> Retained<ProtocolObject<dyn MTLBuffer>> {
        // SAFETY: only the device's handle is read, to make a buffer on it.
        let hal = unsafe { device.as_hal::<Metal>() }.expect("a Metal device");
        let buffer = hal
            .raw_device()
            .newBufferWithLength_options(offset + bytes.len().next_multiple_of(4), options)
            .expect("a buffer");
        if options.contains(MTLResourceOptions::StorageModePrivate) {
            return buffer;
        }
        // SAFETY: shared storage: `contents()` is the buffer's bytes, at least this long, and
        // nothing else holds the new buffer.
        unsafe {
            let start = buffer.contents().as_ptr().cast::<u8>().add(offset);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        }
        buffer
    }

    fn le<T: Copy>(values: &[T], to: impl Fn(T) -> Vec<u8>) -> Vec<u8> {
        values.iter().flat_map(|&v| to(v)).collect()
    }

    #[test]
    fn a_triplane_in_the_hosts_metal_buffer_decodes_as_an_owned_one() {
        let Some((device, queue, name)) = gpu::device() else {
            return;
        };
        let (halves, owned) = halves_and_owned(7, 40, 64);
        let count = ElementCount(halves.len());
        for (sample_type, bytes) in [
            (
                SampleType::F32,
                le(owned.values(), |v| v.to_le_bytes().to_vec()),
            ),
            (SampleType::F16, le(&halves, |h| h.0.to_le_bytes().to_vec())),
        ] {
            // At an offset, as a host's slice of a bigger buffer would be: Metal's own binding
            // alignment, 32 bytes, as the device asks the adapter for it, and a larger one.
            assert_eq!(device.limits().min_storage_buffer_offset_alignment, 32);
            for offset in [32, 256] {
                let host = buffer(
                    &device,
                    &bytes,
                    offset,
                    MTLResourceOptions::StorageModeShared,
                );
                // SAFETY: nothing writes the buffer while it's borrowed.
                let metal = unsafe {
                    MetalSamples::new(&host, ByteOffset(offset as u64), sample_type, count)
                }
                .unwrap();
                let view =
                    TriplaneView::with_metal_buffer(40, 64, 64, metal, PlaneAxes::TRIPOSR, 0.87)
                        .unwrap();
                gpu::same_as_owned(&device, &queue, &name, view, &owned);
            }
        }
    }

    #[test]
    fn a_buffer_the_cpu_cant_read_or_too_short_is_refused() {
        let Some((device, ..)) = gpu::device() else {
            return;
        };
        let bytes = vec![0u8; 64];
        let private = buffer(&device, &bytes, 0, MTLResourceOptions::StorageModePrivate);
        // SAFETY: nothing writes the buffers while they're borrowed.
        let refused = unsafe {
            MetalSamples::new(&private, ByteOffset(0), SampleType::F32, ElementCount(16))
        };
        assert!(
            matches!(refused, Err(FieldError::HostBuffer(_))),
            "{refused:?}"
        );
        let shared = buffer(&device, &bytes, 0, MTLResourceOptions::StorageModeShared);
        let short =
            unsafe { MetalSamples::new(&shared, ByteOffset(0), SampleType::F32, ElementCount(17)) };
        assert!(matches!(short, Err(FieldError::HostBuffer(_))), "{short:?}");
        let odd =
            unsafe { MetalSamples::new(&shared, ByteOffset(2), SampleType::F32, ElementCount(1)) };
        assert!(matches!(odd, Err(FieldError::HostBuffer(_))), "{odd:?}");
    }

    #[test]
    fn a_binding_offset_metal_cant_take_is_refused() {
        let Some((device, queue, name)) = gpu::device() else {
            return;
        };
        let (_, owned) = halves_and_owned(8, 1, 4);
        let bytes = le(owned.values(), |v| v.to_le_bytes().to_vec());
        // 4-byte aligned for the numbers, not 32 for a GPU binding.
        let host = buffer(&device, &bytes, 4, MTLResourceOptions::StorageModeShared);
        let metal =
            unsafe { MetalSamples::new(&host, ByteOffset(4), SampleType::F32, ElementCount(48)) }
                .unwrap();
        let view =
            TriplaneView::with_metal_buffer(1, 4, 4, metal, PlaneAxes::TRIPOSR, 0.87).unwrap();
        let gpu = GpuDecoder::with_device(device, queue, Precision::F32, name).unwrap();
        let decoder = common::random_decoder(&mut Noise::new(1), 3, 8, 1);
        let refused = gpu.decode(view, &decoder, &DecodeOptions::resolution(4));
        assert!(
            matches!(refused, Err(FieldError::HostBuffer(_))),
            "{refused:?}"
        );
    }
}
