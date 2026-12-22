// SPDX-License-Identifier: MPL-2.0
//! Runs `spec/formats/expected.json`, the conformance suite every Sampo3D reader passes
//! (Swift's Sampo3DFormatsTests runs the same file).
use std::path::{Path, PathBuf};

use sampo3d_formats::{Format, FormatError, Mesh, ReadOptions, Resources, Unit, UpAxis, read};
use serde_json::Value;

fn spec() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../spec/formats")
}

struct Folder(PathBuf);

impl Resources for Folder {
    fn load(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(name)).ok()
    }
}

fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::Micrometers => "micrometers",
        Unit::Millimeters => "millimeters",
        Unit::Centimeters => "centimeters",
        Unit::Meters => "meters",
        Unit::Inches => "inches",
        Unit::Feet => "feet",
    }
}

fn volume(mesh: &Mesh) -> f64 {
    let mut total = 0.0f64;
    for part in &mesh.parts {
        for t in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| part.positions[i as usize].map(f64::from));
            total += (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0;
        }
    }
    total
}

fn floats(value: &Value) -> Vec<f32> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect()
}

fn near(a: &[f32], b: &[f32], tolerance: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tolerance)
}

#[test]
fn conformance_suite() {
    let suite: Value =
        serde_json::from_slice(&std::fs::read(spec().join("expected.json")).unwrap()).unwrap();
    let mut failures = Vec::new();
    for case in suite["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let (mut data, format) = match case["file"].as_str() {
            Some(file) => (
                std::fs::read(spec().join("fixtures").join(file)).unwrap(),
                Format::from_extension(Path::new(file).extension().unwrap().to_str().unwrap())
                    .unwrap(),
            ),
            None => (
                case["bytes"].as_str().unwrap().as_bytes().to_vec(),
                Format::from_extension(case["format"].as_str().unwrap()).unwrap(),
            ),
        };
        if let Some(cut) = case["truncate"].as_u64() {
            data.truncate(data.len() - cut as usize);
        }
        let mut options = ReadOptions::default();
        if let Some(o) = case.get("options") {
            options.unit = o["unit"].as_str().map(|u| match u {
                "inches" => Unit::Inches,
                "meters" => Unit::Meters,
                "centimeters" => Unit::Centimeters,
                _ => Unit::Millimeters,
            });
            options.up_axis = o["upAxis"]
                .as_str()
                .map(|a| if a == "y" { UpAxis::Y } else { UpAxis::Z });
            if let Some(max) = o["maximumTriangles"].as_u64() {
                options.maximum_triangles = max;
            }
            if let Some(apply) = o["applyBuildTransforms"].as_bool() {
                options.apply_build_transforms = apply;
            }
        }
        let resources = Folder(spec().join("fixtures"));
        let none = sampo3d_formats::NoResources;
        let result = read(
            &data,
            format,
            &options,
            if case["noResources"].as_bool() == Some(true) {
                &none
            } else {
                &resources
            },
        );
        let mut check = |ok: bool, what: &str| {
            if !ok {
                failures.push(format!("{name}: {what}"));
            }
        };
        if let Some(error) = case["error"].as_str() {
            let matches = matches!(
                (&result, error),
                (Err(FormatError::TooLarge(_)), "tooLarge")
                    | (Err(FormatError::Malformed(_)), "malformed")
                    | (Err(FormatError::Empty), "empty")
            );
            check(matches, &format!("expected {error}, got {result:?}"));
            continue;
        }
        let mesh = match result {
            Ok(mesh) => mesh,
            Err(e) => {
                check(false, &format!("failed: {e}"));
                continue;
            }
        };
        let expect = &case["expect"];
        if let Some(unit) = expect["unit"].as_str() {
            check(unit_name(mesh.source_unit) == unit, "unit");
        }
        if let Some(n) = expect["triangles"].as_u64() {
            check(
                mesh.triangle_count() as u64 == n,
                &format!("triangles {}", mesh.triangle_count()),
            );
        }
        if let Some(n) = expect["parts"].as_u64() {
            check(mesh.parts.len() as u64 == n, "parts");
        }
        if let Some(n) = expect["vertices"].as_u64() {
            check(mesh.parts[0].positions.len() as u64 == n, "vertices");
        }
        if let Some(names) = expect["names"].as_array() {
            let got: Vec<Option<&str>> = mesh.parts.iter().map(|p| p.name.as_deref()).collect();
            let want: Vec<Option<&str>> = names.iter().map(Value::as_str).collect();
            check(got == want, &format!("names {got:?}"));
        }
        let (lo, hi) = mesh.bounds().unwrap();
        if let Some(min) = expect.get("min") {
            check(near(&lo, &floats(min), 0.01), &format!("min {lo:?}"));
        }
        if let Some(max) = expect.get("max") {
            check(near(&hi, &floats(max), 0.01), &format!("max {hi:?}"));
        }
        if let Some(v) = expect["volume"].as_f64() {
            let got = volume(&mesh);
            check((got - v).abs() <= v * 0.001, &format!("volume {got}"));
        }
        if let Some(n) = expect.get("firstNormal") {
            let normal = mesh.parts[0]
                .normals
                .as_ref()
                .map(|n| n[0])
                .unwrap_or_default();
            check(near(&normal, &floats(n), 0.001), "first normal");
        }
        if let Some(c) = expect.get("firstVertexColor") {
            let color = mesh.parts[0]
                .colors
                .as_ref()
                .map(|c| c[0])
                .unwrap_or_default();
            check(
                near(&color, &floats(c), 0.001),
                &format!("first vertex colour {color:?}"),
            );
        }
        if let Some(items) = expect["buildItems"].as_array() {
            let got: Vec<Option<u64>> = mesh
                .parts
                .iter()
                .map(|p| p.build_item.map(|i| i.index as u64))
                .collect();
            let want: Vec<Option<u64>> = items.iter().map(Value::as_u64).collect();
            check(got == want, &format!("build items {got:?}"));
        }
        if let Some(transforms) = expect["itemTransforms"].as_array() {
            let exact = expect["exactItemTransforms"].as_bool() == Some(true);
            check(transforms.len() == mesh.parts.len(), "item transforms");
            for (part, want) in mesh.parts.iter().zip(transforms) {
                let got = part
                    .build_item
                    .map(|i| i.transform.to_vec())
                    .unwrap_or_default();
                let want: Vec<f64> = want
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_f64().unwrap())
                    .collect();
                let ok = got.len() == want.len()
                    && got
                        .iter()
                        .zip(&want)
                        .all(|(g, w)| if exact { g == w } else { (g - w).abs() <= 0.01 });
                check(ok, &format!("item transform {got:?}"));
            }
        }
        if let Some(colors) = expect["partColors"].as_array() {
            for (part, want) in mesh.parts.iter().zip(colors) {
                let ok = match (part.color, want.is_null()) {
                    (None, true) => true,
                    (Some(c), false) => near(&c, &floats(want), 0.001),
                    _ => false,
                };
                check(ok, &format!("part colour {:?}", part.color));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Found by fuzzing: a 3MF whose ZIP headers claim a huge part must fail, not allocate it.
#[test]
fn zip_sizes_are_not_trusted() {
    let mut data = std::fs::read(spec().join("fixtures/pair-inches.3mf")).unwrap();
    // Every header (local and central) for every entry claims 4 GB uncompressed.
    let mut i = 0;
    while i + 30 < data.len() {
        let signature = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        let at = match signature {
            0x0403_4B50 => Some(i + 22),
            0x0201_4B50 => Some(i + 24),
            _ => None,
        };
        if let Some(at) = at {
            data[at..at + 4].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        }
        i += 1;
    }
    let result = read(
        &data,
        Format::ThreeMf,
        &ReadOptions::default(),
        &sampo3d_formats::NoResources,
    );
    assert!(
        matches!(result, Err(FormatError::Malformed(_))),
        "{result:?}"
    );
}

/// Found by fuzzing: a PLY header can promise billions of elements; it must fail at once.
#[test]
fn ply_counts_are_not_trusted() {
    let started = std::time::Instant::now();
    for header in [
        "ply\nformat ascii 1.0\nelement vertex 4000000000\nproperty float x\nend_header\n1 2 3\n",
        "ply\nformat binary_little_endian 1.0\nelement nothing 4000000000\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nend_header\n",
    ] {
        let result = read(
            header.as_bytes(),
            Format::Ply,
            &ReadOptions::default(),
            &sampo3d_formats::NoResources,
        );
        assert!(result.is_err(), "{result:?}");
    }
    assert!(started.elapsed().as_secs() < 1);
}

/// A one-cube 3MF in `unit` whose one build item has `transform`.
fn one_item(unit: &str, transform: &str) -> Vec<u8> {
    use std::io::Write;
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><model unit=\"{unit}\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><object id=\"1\" type=\"model\"><mesh><vertices><vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/><vertex x=\"0\" y=\"0\" z=\"1\"/></vertices><triangles><triangle v1=\"0\" v2=\"2\" v3=\"1\"/><triangle v1=\"0\" v2=\"1\" v3=\"3\"/><triangle v1=\"1\" v2=\"2\" v3=\"3\"/><triangle v1=\"0\" v2=\"3\" v3=\"2\"/></triangles></mesh></object></resources><build><item objectid=\"1\" transform=\"{transform}\"/></build></model>"
    );
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("3D/3dmodel.model", options).unwrap();
    zip.write_all(model.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn read_3mf(data: &[u8], applied: bool) -> Result<Mesh, FormatError> {
    let options = ReadOptions {
        apply_build_transforms: applied,
        ..ReadOptions::default()
    };
    read(
        data,
        Format::ThreeMf,
        &options,
        &sampo3d_formats::NoResources,
    )
}

#[test]
fn item_transforms_that_arent_finite_are_malformed() {
    for transform in [
        "1 0 0 0 1 0 0 0 1 inf 0 0",
        "1 0 0 0 1 0 0 0 1 NaN 0 0",
        "1 0 0 0 1 0 0 0 1 1e400 0 0",
        // Finite in f64, but past the f32 the positions are moved in.
        "1 0 0 0 1 0 0 0 1 1e300 0 0",
    ] {
        for applied in [true, false] {
            let result = read_3mf(&one_item("millimeter", transform), applied);
            assert!(
                matches!(&result, Err(FormatError::Malformed(r)) if r.contains("isn't finite")),
                "{transform} applied {applied}: {result:?}"
            );
        }
    }
    // Finite in f32 as written (2e36 feet), but not once scaled to millimeters (6.1e38).
    for applied in [true, false] {
        let result = read_3mf(&one_item("foot", "1 0 0 0 1 0 0 0 1 2e36 0 0"), applied);
        assert!(
            matches!(&result, Err(FormatError::Malformed(r)) if r.contains("isn't finite")),
            "2e36 feet, applied {applied}: {result:?}"
        );
    }
    // Just inside: 1e36 feet is 3.0e38 mm.
    assert!(read_3mf(&one_item("foot", "1 0 0 0 1 0 0 0 1 1e36 0 0"), false).is_ok());
}

#[test]
fn item_translations_scale_by_the_units_exact_factor() {
    for (unit, along, millimeters) in [
        ("inch", 1.0, 25.4),
        ("foot", 1.0, 304.8),
        ("micron", 1000.0, 1000.0 * 0.001),
        ("centimeter", 0.5, 5.0),
    ] {
        let transform = format!("1 0 0 0 1 0 0 0 1 {along} 0 0");
        let mesh = read_3mf(&one_item(unit, &transform), false).unwrap();
        let item = mesh.parts[0].build_item.unwrap();
        assert_eq!(item.transform[9], millimeters, "{unit}");
    }
}
