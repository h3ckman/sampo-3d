// SPDX-License-Identifier: MPL-2.0
//! The exported calls, as Swift makes them: a sphere-shaped triplane and decoder as files' bytes.

use sampo3d_field_ffi::{
    FieldDecoderChoice, FieldMeshError, FieldMeshOptions, FieldTriplane, field_mesh_from_grid,
    field_mesh_from_triplane,
};

/// A safetensors file of F32 tensors.
fn safetensors(tensors: &[(&str, Vec<usize>, Vec<f32>)]) -> Vec<u8> {
    let mut header = String::from("{");
    let mut data = Vec::new();
    for (n, (name, shape, values)) in tensors.iter().enumerate() {
        let start = data.len();
        for v in values {
            data.extend_from_slice(&v.to_le_bytes());
        }
        if n > 0 {
            header.push(',');
        }
        header += &format!(
            "\"{name}\":{{\"dtype\":\"F32\",\"shape\":{shape:?},\"data_offsets\":[{start},{}]}}",
            data.len()
        );
    }
    header.push('}');
    let mut file = (header.len() as u64).to_le_bytes().to_vec();
    file.extend(header.into_bytes());
    file.extend(data);
    file
}

/// A one-channel triplane whose planes hold x² + y² and z², and a one-layer decoder that
/// gives 0.25 − (x² + y² + z²): a sphere of radius 0.5.
fn sphere() -> (FieldTriplane, String, Vec<u8>) {
    let size = 32;
    let at = |i: usize| ((i as f32 + 0.5) / size as f32 * 2.0 - 1.0) * 0.87;
    let mut values = vec![0.0f32; 3 * size * size];
    for row in 0..size {
        for column in 0..size {
            values[row * size + column] = at(column).powi(2) + at(row).powi(2);
            values[size * size + row * size + column] = at(row).powi(2);
        }
    }
    let triplane = FieldTriplane::Values {
        channels: 1,
        rows: size as u32,
        columns: size as u32,
        values,
        radius: 0.87,
    };
    let json = r#"{
        "format": "sampo3d-triplane-decoder", "version": 1, "featureReduction": "concat",
        "layers": [{ "weight": "w", "bias": "b", "inputs": 3, "outputs": 4, "activation": "none" }],
        "outputs": { "density": 0, "color": [1, 2, 3] },
        "densityBias": 0.0, "densityActivation": "none", "colorActivation": "sigmoid",
        "radius": 0.87, "meshing": { "isoLevel": 0.0, "resolution": 40 },
        "data": { "file": "sphere.safetensors" }
    }"#;
    let mut weight = vec![0.0f32; 12];
    weight[0] = -1.0;
    weight[1] = -1.0;
    let sidecar = safetensors(&[
        ("w", vec![4, 3], weight),
        ("b", vec![4], vec![0.25, 0.0, 0.0, 0.0]),
    ]);
    (triplane, json.to_owned(), sidecar)
}

fn options(decoder: FieldDecoderChoice) -> FieldMeshOptions {
    FieldMeshOptions {
        resolution: None,
        iso_level: None,
        height_mm: 50.0,
        flat_base: true,
        decoder,
        memory_budget: None,
    }
}

#[test]
fn a_triplane_becomes_a_printable_mesh() {
    let (triplane, json, sidecar) = sphere();
    let result =
        field_mesh_from_triplane(triplane, json, sidecar, options(FieldDecoderChoice::Cpu))
            .unwrap();
    assert!(result.closed);
    assert_eq!(result.decoder, "CPU");
    assert_eq!(result.resolution, 40);
    assert_eq!(result.indices.len() as u64, result.triangle_count * 3);
    assert_eq!(result.positions.len() % 3, 0);
    assert!((result.bounds[5] - result.bounds[2] - 50.0).abs() < 1e-3);
    assert!(result.extracted_triangles > 0);
}

#[test]
fn automatic_says_which_decoder_ran() {
    let (triplane, json, sidecar) = sphere();
    let result = field_mesh_from_triplane(
        triplane,
        json,
        sidecar,
        options(FieldDecoderChoice::Automatic),
    )
    .unwrap();
    assert!(result.closed);
    assert!(
        result.decoder == "CPU" || result.decoder.ends_with("-bit"),
        "{}",
        result.decoder
    );
}

#[test]
fn a_grid_becomes_a_printable_mesh() {
    let n = 12;
    let at = |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
    let mut values = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                values.push((at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.7);
            }
        }
    }
    let sidecar = safetensors(&[("sdf", vec![n, n, n], values)]);
    let json = format!(
        r#"{{ "format": "sampo3d-field-grid", "version": 1, "quantity": "signedDistance",
        "shape": [{n}, {n}, {n}], "dtype": "F32", "bounds": {{ "min": [-1, -1, -1], "max": [1, 1, 1] }},
        "isoLevel": 0.0, "inside": "less", "upAxis": "z", "data": {{ "file": "g.safetensors", "tensor": "sdf" }} }}"#
    );
    let result = field_mesh_from_grid(json, sidecar, options(FieldDecoderChoice::Cpu)).unwrap();
    assert!(result.closed);
    assert_eq!(result.decoder, "grid");
    assert_eq!(result.decode_ms, 0.0);
}

#[test]
fn bad_inputs_say_why() {
    let (triplane, json, sidecar) = sphere();
    let mut bad = options(FieldDecoderChoice::Cpu);
    bad.height_mm = 0.0;
    assert!(matches!(
        field_mesh_from_triplane(triplane.clone(), json.clone(), sidecar.clone(), bad),
        Err(FieldMeshError::BadOption { .. })
    ));
    assert!(matches!(
        field_mesh_from_triplane(
            triplane.clone(),
            "{}".into(),
            sidecar.clone(),
            options(FieldDecoderChoice::Cpu)
        ),
        Err(FieldMeshError::BadInput { .. })
    ));
    let mut above = options(FieldDecoderChoice::Cpu);
    above.iso_level = Some(5.0);
    assert_eq!(
        field_mesh_from_triplane(triplane, json, sidecar, above),
        Err(FieldMeshError::NoSurface)
    );
}

/// The C calls (h3ckman/sampo-3d#94): the host's own memory, read in place, on the renderer's
/// GPU context. They give exactly what the UniFFI calls give for the same numbers.
mod c {
    use super::*;
    use sampo3d_field_ffi::c::*;
    use sampo3d_render::Context;

    fn context() -> Option<Context> {
        Context::new_blocking(None)
            .map_err(|e| eprintln!("skipped: no GPU context here ({e})"))
            .ok()
    }

    fn c_options(decoder: u32) -> VkfMeshOptions {
        VkfMeshOptions {
            has_resolution: false,
            resolution: 0,
            has_iso_level: false,
            iso_level: 0.0,
            height_mm: 50.0,
            flat_base: true,
            decoder,
            has_memory_budget: false,
            memory_budget: 0,
        }
    }

    fn numbers(values: *const std::ffi::c_void, count: usize, sample_type: u32) -> VkfSamples {
        VkfSamples {
            values,
            metal_buffer: std::ptr::null(),
            metal_offset: 0,
            count,
            sample_type,
        }
    }

    /// The mesh a C call made: its positions' bits, its indices and its decoder's name.
    fn read(result: *mut MeshResult) -> (Vec<u32>, Vec<u32>, String) {
        let mut count = 0;
        let positions = unsafe {
            let p = vkf_mesh_result_positions(result, &mut count);
            std::slice::from_raw_parts(p, count)
                .iter()
                .map(|v| v.to_bits())
                .collect()
        };
        let indices = unsafe {
            let p = vkf_mesh_result_indices(result, &mut count);
            std::slice::from_raw_parts(p, count).to_vec()
        };
        let mut report = std::mem::MaybeUninit::<VkfMeshReport>::uninit();
        assert_eq!(
            unsafe { vkf_mesh_result_report(result, report.as_mut_ptr()) },
            VKF_OK
        );
        let report = unsafe { report.assume_init() };
        let name = unsafe { std::ffi::CStr::from_ptr(report.decoder.as_ptr()) };
        unsafe { vkf_mesh_result_destroy(result) };
        (positions, indices, name.to_string_lossy().into_owned())
    }

    fn mesh_triplane(
        context: &Context,
        triplane: &VkfTriplane,
        json: &str,
        sidecar: &[u8],
        decoder: u32,
    ) -> Result<(Vec<u32>, Vec<u32>, String), i32> {
        let mut out = std::ptr::null_mut();
        let code = unsafe {
            vkf_mesh_triplane(
                context,
                triplane,
                json.as_ptr(),
                json.len(),
                sidecar.as_ptr(),
                sidecar.len(),
                &c_options(decoder),
                &mut out,
            )
        };
        if code == VKF_OK {
            Ok(read(out))
        } else {
            Err(code)
        }
    }

    fn uniffi(choice: FieldDecoderChoice) -> (Vec<u32>, Vec<u32>) {
        let (triplane, json, sidecar) = sphere();
        let r = field_mesh_from_triplane(triplane, json, sidecar, options(choice)).unwrap();
        (r.positions.iter().map(|v| v.to_bits()).collect(), r.indices)
    }

    fn sphere_values() -> (Vec<f32>, String, Vec<u8>) {
        let (FieldTriplane::Values { values, .. }, json, sidecar) = sphere() else {
            unreachable!()
        };
        (values, json, sidecar)
    }

    fn triplane(samples: VkfSamples) -> VkfTriplane {
        VkfTriplane {
            samples,
            channels: 1,
            rows: 32,
            columns: 32,
            radius: 0.87,
        }
    }

    #[test]
    fn the_hosts_numbers_mesh_as_the_uniffi_calls_mesh_them() {
        let Some(context) = context() else {
            return;
        };
        let (values, json, sidecar) = sphere_values();
        let borrowed = triplane(numbers(
            values.as_ptr().cast(),
            values.len(),
            VKF_SAMPLES_F32,
        ));
        for (code, choice) in [
            (VKF_DECODER_CPU, FieldDecoderChoice::Cpu),
            (VKF_DECODER_GPU, FieldDecoderChoice::Gpu),
        ] {
            let (positions, indices, used) =
                mesh_triplane(&context, &borrowed, &json, &sidecar, code).unwrap();
            assert_eq!((positions, indices), uniffi(choice), "{used}");
        }
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_triplane_in_the_hosts_metal_buffer_meshes_as_its_numbers_do() {
        use objc2_metal::{MTLBuffer, MTLDevice, MTLResourceOptions};
        use wgpu::hal::api::Metal;
        let Some(context) = context() else {
            return;
        };
        let (values, json, sidecar) = sphere_values();
        // The renderer's device, as a host sets its model's preferredMetalDevice to it.
        let hal = unsafe { context.device().as_hal::<Metal>() }.expect("Metal");
        let buffer = hal
            .raw_device()
            .newBufferWithLength_options(values.len() * 4, MTLResourceOptions::StorageModeShared)
            .unwrap();
        unsafe {
            std::ptr::copy_nonoverlapping(
                values.as_ptr(),
                buffer.contents().as_ptr().cast::<f32>(),
                values.len(),
            );
        }
        let in_buffer = triplane(VkfSamples {
            values: std::ptr::null(),
            metal_buffer: (&*buffer as *const objc2::runtime::ProtocolObject<dyn MTLBuffer>).cast(),
            metal_offset: 0,
            count: values.len(),
            sample_type: VKF_SAMPLES_F32,
        });
        let from_buffer = mesh_triplane(&context, &in_buffer, &json, &sidecar, VKF_DECODER_GPU);
        let (positions, indices, _) = from_buffer.unwrap();
        assert_eq!((positions, indices), uniffi(FieldDecoderChoice::Gpu));
        drop(hal);
    }

    #[test]
    fn a_16_bit_grid_meshes_as_the_same_grid_widened() {
        let n = 12;
        let at = |i: usize| -1.0 + 2.0 * i as f32 / (n - 1) as f32;
        // Signed distances in sixteenths, which halves hold exactly.
        let mut floats = Vec::new();
        for i in 0..n {
            for j in 0..n {
                for k in 0..n {
                    let d = (at(i).powi(2) + at(j).powi(2) + at(k).powi(2)).sqrt() - 0.7;
                    floats.push((d * 16.0).round() / 16.0);
                }
            }
        }
        let halves: Vec<u16> = floats
            .iter()
            .map(|&v: &f32| {
                if v == 0.0 {
                    return 0;
                }
                let bits = v.to_bits();
                let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
                ((bits >> 16) & 0x8000) as u16
                    | ((exponent as u16) << 10)
                    | ((bits >> 13) & 0x3ff) as u16
            })
            .collect();
        let grid = |samples| VkfGrid {
            samples,
            shape: [n as u32; 3],
            min: [-1.0; 3],
            max: [1.0; 3],
            iso_level: 0.0,
            inside: VKF_INSIDE_LESS,
        };
        let mesh = |grid: VkfGrid| {
            let mut out = std::ptr::null_mut();
            let code = unsafe { vkf_mesh_grid(&grid, &c_options(VKF_DECODER_CPU), &mut out) };
            assert_eq!(code, VKF_OK);
            read(out)
        };
        let from_halves = mesh(grid(numbers(
            halves.as_ptr().cast(),
            halves.len(),
            VKF_SAMPLES_F16,
        )));
        let from_floats = mesh(grid(numbers(
            floats.as_ptr().cast(),
            floats.len(),
            VKF_SAMPLES_F32,
        )));
        assert_eq!(from_halves, from_floats);
        assert_eq!(from_halves.2, "grid");
    }

    #[test]
    fn bad_calls_say_why_and_make_nothing() {
        let floats = vec![0.0f32; 8];
        let mut out = std::ptr::null_mut();
        let grid = VkfGrid {
            samples: VkfSamples {
                values: floats.as_ptr().cast(),
                metal_buffer: floats.as_ptr().cast(),
                metal_offset: 0,
                count: 8,
                sample_type: VKF_SAMPLES_F32,
            },
            shape: [2; 3],
            min: [-1.0; 3],
            max: [1.0; 3],
            iso_level: 0.0,
            inside: VKF_INSIDE_LESS,
        };
        let options = c_options(VKF_DECODER_CPU);
        let code = unsafe { vkf_mesh_grid(&grid, &options, &mut out) };
        assert_eq!(code, VKF_ERR_BAD_INPUT, "both values and a buffer");
        assert!(out.is_null());
        let message = unsafe { std::ffi::CStr::from_ptr(vkf_last_error()) };
        assert!(
            message.to_string_lossy().contains("exactly one"),
            "{message:?}"
        );
        assert_eq!(
            unsafe { vkf_mesh_grid(&grid, &options, std::ptr::null_mut()) },
            VKF_ERR_BAD_INPUT
        );
        let mut wrong = grid;
        wrong.samples.metal_buffer = std::ptr::null();
        wrong.samples.sample_type = 7;
        assert_eq!(
            unsafe { vkf_mesh_grid(&wrong, &options, &mut out) },
            VKF_ERR_BAD_INPUT
        );
    }

    #[test]
    fn over_the_budget_gives_the_numbers() {
        let Some(context) = context() else {
            return;
        };
        let (values, json, sidecar) = sphere_values();
        let borrowed = triplane(numbers(
            values.as_ptr().cast(),
            values.len(),
            VKF_SAMPLES_F32,
        ));
        let mut options = c_options(VKF_DECODER_CPU);
        options.has_memory_budget = true;
        options.memory_budget = 1024;
        let mut out = std::ptr::null_mut();
        let code = unsafe {
            vkf_mesh_triplane(
                &context,
                &borrowed,
                json.as_ptr(),
                json.len(),
                sidecar.as_ptr(),
                sidecar.len(),
                &options,
                &mut out,
            )
        };
        assert_eq!(code, VKF_ERR_OVER_MEMORY_BUDGET);
        let (mut needed, mut budget) = (0, 0);
        unsafe { vkf_last_error_memory(&mut needed, &mut budget) };
        assert_eq!(budget, 1024);
        assert!(needed > budget);
    }
}
