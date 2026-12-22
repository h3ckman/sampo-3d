// SPDX-License-Identifier: MPL-2.0
//! What the 3MF reader accepts, pinned across quick-xml and zip upgrades: files that real tools
//! write and that Sampo3D 0.3.0 opened must keep opening (h3ckman/sampo-3d#48).
use std::io::Write;

use sampo3d_formats::{Format, Mesh, NoResources, ReadOptions, read};

/// A unit cube, one object, with `head` in front of `<model>` and `inside` as its first child.
fn model(head: &[u8], inside: &[u8], name: &[u8]) -> Vec<u8> {
    let mut xml = Vec::new();
    xml.extend_from_slice(head);
    xml.extend_from_slice(
        b"<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">",
    );
    xml.extend_from_slice(inside);
    xml.extend_from_slice(b"<resources><object id=\"1\" type=\"model\" name=\"");
    xml.extend_from_slice(name);
    xml.extend_from_slice(
        b"\"><mesh><vertices>\
          <vertex x=\"0\" y=\"0\" z=\"0\"/><vertex x=\"1\" y=\"0\" z=\"0\"/>\
          <vertex x=\"1\" y=\"1\" z=\"0\"/><vertex x=\"0\" y=\"1\" z=\"0\"/>\
          <vertex x=\"0\" y=\"0\" z=\"1\"/><vertex x=\"1\" y=\"0\" z=\"1\"/>\
          <vertex x=\"1\" y=\"1\" z=\"1\"/><vertex x=\"0\" y=\"1\" z=\"1\"/>\
          </vertices><triangles>\
          <triangle v1=\"0\" v2=\"2\" v3=\"1\"/><triangle v1=\"0\" v2=\"3\" v3=\"2\"/>\
          <triangle v1=\"4\" v2=\"5\" v3=\"6\"/><triangle v1=\"4\" v2=\"6\" v3=\"7\"/>\
          <triangle v1=\"0\" v2=\"1\" v3=\"5\"/><triangle v1=\"0\" v2=\"5\" v3=\"4\"/>\
          <triangle v1=\"1\" v2=\"2\" v3=\"6\"/><triangle v1=\"1\" v2=\"6\" v3=\"5\"/>\
          <triangle v1=\"2\" v2=\"3\" v3=\"7\"/><triangle v1=\"2\" v2=\"7\" v3=\"6\"/>\
          <triangle v1=\"3\" v2=\"0\" v3=\"4\"/><triangle v1=\"3\" v2=\"4\" v3=\"7\"/>\
          </triangles></mesh></object></resources>\
          <build><item objectid=\"1\"/></build></model>",
    );
    xml
}

/// A 3MF package holding `model` as its one model part, stored uncompressed.
fn package(model: &[u8]) -> Vec<u8> {
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let parts: [(&str, &[u8]); 3] = [
        (
            "[Content_Types].xml",
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>",
        ),
        (
            "_rels/.rels",
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>",
        ),
        ("3D/3dmodel.model", model),
    ];
    for (name, bytes) in parts {
        writer.start_file(name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn read_cube(model: &[u8]) -> Mesh {
    let data = package(model);
    match read(
        &data,
        Format::ThreeMf,
        &ReadOptions::default(),
        &NoResources,
    ) {
        Ok(mesh) => mesh,
        Err(error) => panic!(
            "{error:?} for a model starting {:?}",
            String::from_utf8_lossy(&model[..model.len().min(80)])
        ),
    }
}

fn triangles(mesh: &Mesh) -> usize {
    mesh.parts.iter().map(|p| p.indices.len() / 3).sum()
}

/// The XML declaration never rejects a file: the reader only takes the version from it, and a
/// declaration it can't read means XML 1.0, as an undeclared one does.
#[test]
fn any_xml_declaration_opens() {
    for head in [
        &b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>"[..],
        b"<?xml version=\"1.1\"?>",
        b"",
        b"<?xml encoding=\"UTF-8\" version=\"1.0\"?>",
        b"<?xml encoding=\"UTF-8\"?>",
        b"<?xml?>",
        b"<?xml version=\"2.0\"?>",
        b"<?xml version=\"1.0\" standalone=\"maybe\"?>",
    ] {
        let mesh = read_cube(&model(head, b"", b"Cube"));
        assert_eq!(triangles(&mesh), 12, "{:?}", String::from_utf8_lossy(head));
    }
}

/// Bytes that aren't UTF-8 (a Latin-1 "ü" in a name or in metadata text, as some exporters
/// write) don't reject a file; the geometry reads as before.
#[test]
fn non_utf8_bytes_open() {
    let head = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    for (inside, name) in [
        (&b""[..], &b"W\xFCrfel"[..]),
        (b"<metadata name=\"Title\">Gr\xFC\xDFe</metadata>", b"Cube"),
        (
            b"<metadata name=\"Ti\xFCtle\">Gr\xFC\xDFe</metadata>",
            b"W\xFCrfel",
        ),
    ] {
        let mesh = read_cube(&model(head, inside, name));
        assert_eq!(triangles(&mesh), 12);
    }
}
