// SPDX-License-Identifier: MPL-2.0
//! The STL and 3MF writers: forge-ios MeshKit's "Files" cases (`ExportTests`), and round trips
//! through the core's own readers.

use std::io::{Cursor, Read};

use sampo3d_formats::{
    Format, IDENTITY, NoResources, ReadOptions, ThreeMfMetadata, ThreeMfObject, ThreeMfPackage,
    WriteError, read, write_stl,
};
use sampo3d_mesh::{Mesh, RepairOptions};

/// A box from the origin to `max`, outward faces, eight shared corners.
fn cube(max: [f32; 3]) -> (Vec<[f32; 3]>, Vec<u32>) {
    let m = Mesh::axis_box([0.0; 3], max);
    (m.positions.clone(), m.flat_indices())
}

fn object(name: &str, transform: [f64; 12]) -> ThreeMfObject {
    let (positions, indices) = cube([10.0; 3]);
    ThreeMfObject {
        name: name.into(),
        positions,
        indices,
        transform,
    }
}

fn meta(name: &str, value: &str) -> ThreeMfMetadata {
    ThreeMfMetadata {
        name: name.into(),
        value: value.into(),
    }
}

/// MeshKit's provenance, as the app passes it: four well-known names.
fn provenance(title: &str, application: &str, date: &str, source: &str) -> Vec<ThreeMfMetadata> {
    vec![
        meta("Title", title),
        meta("Application", application),
        meta("CreationDate", date),
        meta("Description", source),
    ]
}

/// Every entry of a zip, read in full (which checks each entry's CRC-32).
fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("a zip");
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data)
                .expect("the entry reads and its CRC-32 matches");
            (file.name().unwrap().into_owned(), data)
        })
        .collect()
}

fn text(bytes: &[u8], name: &str) -> String {
    let (_, data) = entries(bytes)
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no {name}"));
    String::from_utf8(data).unwrap()
}

fn read_3mf(bytes: &[u8]) -> sampo3d_formats::Mesh {
    read(
        bytes,
        Format::ThreeMf,
        &ReadOptions::default(),
        &NoResources,
    )
    .unwrap()
}

/// `ExportTests.stlRoundTrip`
#[test]
fn binary_stl_round_trips() {
    let (positions, indices) = cube([10.0, 20.0, 30.0]);
    let bytes = write_stl(&positions, &indices, "solid scan").unwrap();
    assert_eq!(bytes.len(), 84 + 12 * 50);
    assert!(!bytes.starts_with(b"solid"));
    assert!(bytes.starts_with(b"binary solid scan\0"));
    let back = read(&bytes, Format::Stl, &ReadOptions::default(), &NoResources).unwrap();
    let part = &back.parts[0];
    let mesh = Mesh::from_flat(part.positions.clone(), &part.indices).unwrap();
    let (repaired, report) = mesh.repaired(&RepairOptions::default());
    assert!(report.health.is_watertight());
    assert!((repaired.signed_volume() - 6000.0).abs() < 1e-3);
}

#[test]
fn stl_headers_are_the_callers_and_normals_follow_the_winding() {
    let (positions, indices) = cube([10.0; 3]);
    let bytes = write_stl(&positions, &indices, "Thingforge Originals").unwrap();
    assert!(bytes.starts_with(b"Thingforge Originals\0"));
    // The first triangle is on the bottom: its normal points down.
    let normal: Vec<f32> = (0..3)
        .map(|k| f32::from_le_bytes(bytes[84 + 4 * k..88 + 4 * k].try_into().unwrap()))
        .collect();
    assert_eq!(normal, [0.0, 0.0, -1.0]);
    // A long header is cut at 80 bytes, never mid-character.
    let long = "é".repeat(50);
    let bytes = write_stl(&positions, &indices, &long).unwrap();
    assert_eq!(
        &bytes[..80],
        [long.as_bytes()[..80].to_vec()].concat().as_slice()
    );
    let bytes = write_stl(&positions, &indices, &format!("x{long}")).unwrap();
    assert_eq!(bytes[79], 0, "the half character is left out");
}

/// `ExportTests.threeMF`
#[test]
fn a_3mf_is_a_zip_with_the_model_in_millimeters_and_its_metadata() {
    let package = ThreeMfPackage {
        objects: vec![object("Knob", IDENTITY)],
        metadata: provenance(
            "Knob <scan>",
            "Forge 1.0",
            "2026-12-11",
            "Object Capture & on-device reconstruction",
        ),
        ..ThreeMfPackage::default()
    };
    let bytes = package.write().unwrap();
    assert!(bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]));
    let names: Vec<String> = entries(&bytes).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        ["[Content_Types].xml", "_rels/.rels", "3D/3dmodel.model"]
    );
    let model = text(&bytes, "3D/3dmodel.model");
    assert!(model.contains("unit=\"millimeter\""));
    assert!(model.contains("Knob &lt;scan&gt;"));
    assert!(model.contains("Object Capture &amp; on-device"));
    assert!(model.contains("<metadata name=\"CreationDate\">2026-12-11</metadata>"));
    assert_eq!(model.matches("<triangle ").count(), 12);
    let back = read_3mf(&bytes);
    assert_eq!(back.parts.len(), 1);
    assert_eq!(back.parts[0].name.as_deref(), Some("Knob"));
    assert_eq!(back.triangle_count(), 12);
}

/// `ExportTests.threeMFObjects`
#[test]
fn several_objects_each_get_a_build_item_and_the_thumbnail_travels() {
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let moved = [
        1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 12.5, -3.0, 0.125,
    ];
    let package = ThreeMfPackage {
        objects: vec![object("Box & lid", IDENTITY), object("Moved", moved)],
        metadata: provenance("Plate", "Forge 1.0", "2026-12-11", "A kept plate"),
        thumbnail: Some(png.clone()),
        ..ThreeMfPackage::default()
    };
    let bytes = package.write().unwrap();
    let model = text(&bytes, "3D/3dmodel.model");
    assert!(model.contains("<object id=\"1\" type=\"model\" name=\"Box &amp; lid\">"));
    assert!(model.contains("<item objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 0 0 0\"/>"));
    assert!(model.contains("<item objectid=\"2\" transform=\"1 0 0 0 1 0 0 0 1 12.5 -3 0.125\"/>"));
    assert_eq!(model.matches("<triangle ").count(), 24);
    let rels = text(&bytes, "_rels/.rels");
    assert!(rels.contains("Target=\"/Metadata/thumbnail.png\""));
    assert!(rels.contains("relationships/metadata/thumbnail"));
    assert!(text(&bytes, "[Content_Types].xml").contains("ContentType=\"image/png\""));
    let stored = entries(&bytes)
        .into_iter()
        .find(|(n, _)| n == "Metadata/thumbnail.png")
        .unwrap()
        .1;
    assert_eq!(stored, png);

    // Read back by the core: two parts, the second where its transform put it.
    let back = read_3mf(&bytes);
    assert_eq!(back.parts.len(), 2);
    let lo = |p: &sampo3d_formats::Part| {
        p.positions
            .iter()
            .fold([f32::INFINITY; 3], |m, q| [0, 1, 2].map(|k| m[k].min(q[k])))
    };
    assert_eq!(lo(&back.parts[0]), [0.0, 0.0, 0.0]);
    assert_eq!(lo(&back.parts[1]), [12.5, -3.0, 0.125]);
}

/// `ExportTests.crc`: the archive is the zip crate's, so its CRC-32s are checked by reading
/// every entry back, and a changed byte is caught.
#[test]
fn entries_carry_crc32s_that_catch_a_changed_byte() {
    let package = ThreeMfPackage {
        objects: vec![object("Box", IDENTITY)],
        thumbnail: Some(b"\x89PNG\r\n\x1a\nnot really an image".to_vec()),
        ..ThreeMfPackage::default()
    };
    let bytes = package.write().unwrap();
    assert_eq!(entries(&bytes).len(), 4);
    // The thumbnail's bytes are the last entry's; deflate may leave them readable. Change one
    // byte inside that entry's data and the read must fail.
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let start = archive
        .by_name("Metadata/thumbnail.png")
        .unwrap()
        .data_start()
        .unwrap() as usize;
    let mut broken = bytes.clone();
    broken[start + 2] ^= 0x01;
    let mut archive = zip::ZipArchive::new(Cursor::new(broken)).unwrap();
    let mut entry = archive.by_name("Metadata/thumbnail.png").unwrap();
    let mut sink = Vec::new();
    assert!(entry.read_to_end(&mut sink).is_err());
}

#[test]
fn the_same_input_writes_the_same_bytes() {
    let package = ThreeMfPackage {
        objects: vec![object("A", IDENTITY)],
        metadata: vec![meta("Title", "A")],
        ..ThreeMfPackage::default()
    };
    assert_eq!(package.write().unwrap(), package.write().unwrap());
}

#[test]
fn namespaced_metadata_carries_the_apps_records() {
    let package = ThreeMfPackage {
        objects: vec![object("Spacer", IDENTITY)],
        metadata: vec![
            meta("Title", "Spacer"),
            meta("tf:generator", r#"{"id":"spacer","version":1}"#),
        ],
        namespaces: vec![("tf".into(), "https://example.com/thingforge/2026".into())],
        thumbnail: None,
    };
    let bytes = package.write().unwrap();
    let model = text(&bytes, "3D/3dmodel.model");
    assert!(model.contains("xmlns:tf=\"https://example.com/thingforge/2026\""));
    assert!(model.contains(
        "<metadata name=\"tf:generator\">{&quot;id&quot;:&quot;spacer&quot;,&quot;version&quot;:1}</metadata>"
    ));
    assert_eq!(read_3mf(&bytes).triangle_count(), 12);
}

#[test]
fn what_a_3mf_cant_hold_is_an_error() {
    let ok = || ThreeMfPackage {
        objects: vec![object("A", IDENTITY)],
        ..ThreeMfPackage::default()
    };
    let invalid = |p: ThreeMfPackage| matches!(p.write(), Err(WriteError::Invalid(_)));
    assert!(invalid(ThreeMfPackage::default()), "no objects");
    let mut p = ok();
    p.metadata.push(meta("generator", "x"));
    assert!(invalid(p), "an unknown name without a namespace");
    let mut p = ok();
    p.metadata.push(meta("tf:generator", "x"));
    assert!(invalid(p), "an undeclared prefix");
    let mut p = ok();
    p.metadata = vec![meta("Title", "A"), meta("Title", "B")];
    assert!(invalid(p), "a metadata name given twice");
    let mut p = ok();
    p.namespaces = vec![
        ("tf".into(), "https://a".into()),
        ("tf".into(), "https://b".into()),
    ];
    assert!(invalid(p), "a prefix declared twice");
    for reserved in ["xml", "xmlns", "XMLfoo"] {
        let mut p = ok();
        p.namespaces = vec![(reserved.into(), "https://a".into())];
        assert!(invalid(p), "the reserved prefix {reserved}");
    }
    let mut p = ok();
    p.objects[0].indices[0..3].copy_from_slice(&[0, 0, 1]);
    assert!(invalid(p), "a triangle that repeats a vertex");
    let mut p = ok();
    p.objects[0].name = "Box\u{0007}".into();
    assert!(invalid(p), "a name with a control character");
    let mut p = ok();
    p.metadata.push(meta("Title", "A\u{FFFF}"));
    assert!(invalid(p), "a value with U+FFFF");
    let mut p = ok();
    p.metadata
        .push(meta("Description", "Two lines\nand a\ttab"));
    assert!(
        p.write().is_ok(),
        "tab, line feed and carriage return are text"
    );
    let mut p = ok();
    p.thumbnail = Some(b"GIF89a".to_vec());
    assert!(invalid(p), "a thumbnail that isn't a PNG");
    let mut p = ok();
    p.objects[0].transform[9] = f64::NAN;
    assert!(invalid(p), "a transform that isn't finite");
    let mut p = ok();
    p.objects[0].indices.push(99);
    assert!(matches!(p.write(), Err(WriteError::BadIndices(_))));
    assert!(matches!(
        write_stl(&[[0.0; 3]], &[0, 0, 1], "x"),
        Err(WriteError::BadIndices(_))
    ));
}

/// A plate the writer made reads back as it was written: each object its own build item, in
/// order, with its exact transform beside its mesh (or applied, by default).
#[test]
fn a_written_plate_reads_back_with_its_items_and_transforms() {
    // A quarter turn about Z, then 12.5 mm right, 3.25 mm back and 0.125 up.
    let turned = [
        0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 12.5, -3.25, 0.125,
    ];
    let package = ThreeMfPackage {
        objects: vec![object("Box", IDENTITY), object("Turned", turned)],
        ..ThreeMfPackage::default()
    };
    let bytes = package.write().unwrap();

    let options = ReadOptions {
        apply_build_transforms: false,
        ..ReadOptions::default()
    };
    let kept = read(&bytes, Format::ThreeMf, &options, &NoResources).unwrap();
    assert_eq!(kept.parts.len(), 2);
    for (n, (part, written)) in kept.parts.iter().zip(&package.objects).enumerate() {
        let item = part.build_item.expect("a build item");
        assert_eq!(item.index, n);
        assert_eq!(
            item.transform, written.transform,
            "the transform as written"
        );
        assert_eq!(part.name.as_deref(), Some(written.name.as_str()));
        // Positions in the object's own coordinates: the cube's corners, unmoved.
        let lo = part
            .positions
            .iter()
            .fold([f32::INFINITY; 3], |m, q| [0, 1, 2].map(|k| m[k].min(q[k])));
        assert_eq!(lo, [0.0, 0.0, 0.0]);
    }

    let placed = read_3mf(&bytes);
    let item = placed.parts[1].build_item.unwrap();
    assert_eq!(item.transform, turned);
    let lo = placed.parts[1]
        .positions
        .iter()
        .fold([f32::INFINITY; 3], |m, q| [0, 1, 2].map(|k| m[k].min(q[k])));
    // The 10 mm cube turned a quarter (x → y, y → −x) and moved.
    assert_eq!(lo, [12.5 - 10.0, -3.25, 0.125]);
}
