// SPDX-License-Identifier: MPL-2.0
//! The input formats: each example in spec/formats/examples/ is valid against its schema, and
//! manifests with their sidecars load, or fail loudly when the parts disagree.

mod common;

use std::path::PathBuf;

use common::safetensors;
use sampo3d_field::{Decoder, FieldError, FieldGrid, Inside, Triplane};

fn spec(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../spec/formats")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

#[test]
fn every_example_matches_its_schema() {
    for name in ["triplane", "triplane-decoder", "field-grid"] {
        let schema = spec(&format!("{name}.schema.json"));
        let example = spec(&format!("examples/{name}.json"));
        let validator = jsonschema::draft202012::new(&schema).expect("a valid schema");
        let errors: Vec<String> = validator
            .iter_errors(&example)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn the_schemas_refuse_what_the_reader_refuses() {
    let schema = spec("triplane.schema.json");
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let mut example = spec("examples/triplane.json");
    example["version"] = 2.into();
    assert!(!validator.is_valid(&example));
    let mut example = spec("examples/triplane.json");
    example["sampling"]["alignCorners"] = true.into();
    assert!(!validator.is_valid(&example));
    let mut example = spec("examples/triplane.json");
    example["extra"] = 1.into();
    assert!(!validator.is_valid(&example));
}

/// The TripoSR-shaped example manifests, with tiny sidecars of the shapes they name.
fn example_triplane_files(planes: Vec<f32>, half: bool) -> (String, Vec<u8>) {
    let mut json = spec("examples/triplane.json");
    json["shape"] = serde_json::json!([3, 2, 4, 4]);
    json["dtype"] = (if half { "F16" } else { "F32" }).into();
    let sidecar = safetensors(&[("triplane", vec![3, 2, 4, 4], planes)], half);
    (json.to_string(), sidecar)
}

#[test]
fn a_triplane_loads_from_its_manifest() {
    let values: Vec<f32> = (0..96).map(|v| v as f32 / 8.0).collect();
    for half in [false, true] {
        let (json, sidecar) = example_triplane_files(values.clone(), half);
        let triplane = Triplane::from_manifest(&json, &sidecar).unwrap();
        assert_eq!(
            (triplane.channels(), triplane.rows(), triplane.columns()),
            (2, 4, 4)
        );
        assert_eq!(triplane.values(), &values[..]);
        assert_eq!(triplane.radius(), 0.87);
    }
}

#[test]
fn a_triplane_that_disagrees_with_its_manifest_is_refused() {
    let (json, _) = example_triplane_files(vec![0.0; 96], false);
    let wrong_shape = safetensors(&[("triplane", vec![3, 2, 4, 3], vec![0.0; 72])], false);
    assert!(matches!(
        Triplane::from_manifest(&json, &wrong_shape),
        Err(FieldError::Mismatch(_))
    ));
    let wrong_dtype = safetensors(&[("triplane", vec![3, 2, 4, 4], vec![0.0; 96])], true);
    assert!(matches!(
        Triplane::from_manifest(&json, &wrong_dtype),
        Err(FieldError::Mismatch(_))
    ));
    let wrong_name = safetensors(&[("planes", vec![3, 2, 4, 4], vec![0.0; 96])], false);
    assert!(matches!(
        Triplane::from_manifest(&json, &wrong_name),
        Err(FieldError::Sidecar(_))
    ));
    let newer = json.replace("\"version\":1", "\"version\":2");
    assert!(matches!(
        Triplane::from_manifest(&newer, &wrong_shape),
        Err(FieldError::Manifest(m)) if m.contains("version 2")
    ));
    let other = json.replace("sampo3d-triplane", "sampo3d-field-grid");
    assert!(matches!(
        Triplane::from_manifest(&other, &wrong_shape),
        Err(FieldError::Manifest(_))
    ));
}

/// The decoder example, cut down to 6 → 8 → 4 so its sidecar stays small.
fn small_decoder_files() -> (String, Vec<u8>) {
    let mut json = spec("examples/triplane-decoder.json");
    let layers = serde_json::json!([
        { "weight": "layers.0.weight", "bias": "layers.0.bias", "inputs": 6, "outputs": 8, "activation": "silu" },
        { "weight": "layers.2.weight", "inputs": 8, "outputs": 4, "activation": "none" }
    ]);
    json["layers"] = layers;
    let sidecar = safetensors(
        &[
            (
                "layers.0.weight",
                vec![8, 6],
                (0..48).map(|v| v as f32 / 48.0).collect(),
            ),
            ("layers.0.bias", vec![8], vec![0.5; 8]),
            (
                "layers.2.weight",
                vec![4, 8],
                (0..32).map(|v| v as f32 / -32.0).collect(),
            ),
        ],
        false,
    );
    (json.to_string(), sidecar)
}

#[test]
fn a_decoder_loads_from_its_manifest() {
    let (json, sidecar) = small_decoder_files();
    let decoder = Decoder::from_manifest(&json, &sidecar).unwrap();
    assert_eq!(decoder.layers.len(), 2);
    assert_eq!(decoder.layers[0].bias.as_deref(), Some(&[0.5; 8][..]));
    assert_eq!(decoder.layers[1].bias, None);
    assert_eq!(decoder.density_bias, -1.0);
    assert_eq!(decoder.meshing.iso_level, Some(25.0));
    assert_eq!(decoder.meshing.resolution, Some(256));
    // It reads a two-channel triplane, concatenated: 6 inputs.
    let (tj, ts) = example_triplane_files(vec![0.25; 96], false);
    let triplane = Triplane::from_manifest(&tj, &ts).unwrap();
    let sample = decoder.query(&triplane, [0.0; 3]).unwrap();
    assert!(sample.density > 0.0 && sample.color.iter().all(|c| (0.0..=1.0).contains(c)));
}

#[test]
fn a_decoder_whose_layers_dont_chain_is_refused() {
    let (json, sidecar) = small_decoder_files();
    let broken = json.replace("\"inputs\":8", "\"inputs\":7");
    assert!(matches!(
        Decoder::from_manifest(&broken, &sidecar),
        Err(FieldError::Mismatch(_))
    ));
    let unknown = json.replace("\"exp\"", "\"cube\"");
    assert!(matches!(
        Decoder::from_manifest(&unknown, &sidecar),
        Err(FieldError::Manifest(_))
    ));
    // A triplane of another radius.
    let decoder = Decoder::from_manifest(&json, &sidecar).unwrap();
    let (tj, ts) = example_triplane_files(vec![0.0; 96], false);
    let tj = tj.replace("0.87", "0.5");
    let triplane = Triplane::from_manifest(&tj, &ts).unwrap();
    assert!(matches!(
        decoder.query(&triplane, [0.0; 3]),
        Err(FieldError::Mismatch(_))
    ));
}

#[test]
fn a_grid_loads_from_its_manifest_and_meshes() {
    let mut json = spec("examples/field-grid.json");
    json["shape"] = serde_json::json!([3, 3, 3]);
    // Only the middle sample is inside.
    let mut values = vec![0.0f32; 27];
    values[13] = 50.0;
    let sidecar = safetensors(&[("density", vec![3, 3, 3], values)], false);
    let grid = FieldGrid::from_manifest(&json.to_string(), &sidecar).unwrap();
    assert_eq!(grid.inside(), Inside::Greater);
    assert_eq!(grid.iso_level(), 25.0);
    let mesh = grid.mesh().unwrap();
    assert!(mesh.is_watertight());
    // A grid saying a density is inside where it's less is refused.
    json["inside"] = "less".into();
    assert!(matches!(
        FieldGrid::from_manifest(&json.to_string(), &sidecar),
        Err(FieldError::Mismatch(_))
    ));
}

#[test]
fn files_load_from_disk_beside_their_manifest() {
    let dir = std::env::temp_dir().join(format!("sampo3d-field-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (json, sidecar) = example_triplane_files(vec![1.0; 96], false);
    std::fs::write(dir.join("chair.triplane.json"), json).unwrap();
    std::fs::write(dir.join("chair.triplane.safetensors"), sidecar).unwrap();
    let triplane = Triplane::load(&dir.join("chair.triplane.json")).unwrap();
    assert_eq!(triplane.values().len(), 96);
    assert!(matches!(
        Triplane::load(&dir.join("missing.json")),
        Err(FieldError::Io(_))
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The sidecar a manifest names must stay inside the manifest's folder.
#[test]
fn a_sidecar_outside_the_manifest_folder_is_refused() {
    let root = std::env::temp_dir().join(format!("sampo3d-field-paths-{}", std::process::id()));
    let folder = root.join("pack");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    let (json, sidecar) = example_triplane_files(vec![1.0; 96], false);
    // A secret beside the folder, and copies of the sidecar inside it.
    std::fs::write(root.join("secret.safetensors"), &sidecar).unwrap();
    std::fs::write(folder.join("sub/planes.safetensors"), &sidecar).unwrap();
    std::os::unix::fs::symlink(
        root.join("secret.safetensors"),
        folder.join("link.safetensors"),
    )
    .unwrap();
    let manifest = |file: &str| {
        let path = folder.join("chair.triplane.json");
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["data"]["file"] = file.into();
        std::fs::write(&path, value.to_string()).unwrap();
        path
    };
    // Inside, in a subfolder: allowed.
    assert!(Triplane::load(&manifest("sub/planes.safetensors")).is_ok());
    assert!(Triplane::load(&manifest("./sub/planes.safetensors")).is_ok());
    // Out of the folder by "..", by an absolute path, or through a link: refused, and said why.
    let absolute = root.join("secret.safetensors");
    for file in [
        "../secret.safetensors",
        "sub/../../secret.safetensors",
        absolute.to_str().unwrap(),
        "link.safetensors",
        "",
    ] {
        match Triplane::load(&manifest(file)) {
            Err(FieldError::Manifest(m)) => {
                assert!(m.contains("inside the manifest's folder"), "{m}")
            }
            other => panic!("{file:?}: {other:?}"),
        }
    }
    std::fs::remove_dir_all(&root).unwrap();
}
