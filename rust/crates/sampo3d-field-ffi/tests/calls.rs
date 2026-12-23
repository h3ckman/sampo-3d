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
