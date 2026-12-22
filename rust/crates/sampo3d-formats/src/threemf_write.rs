// SPDX-License-Identifier: MPL-2.0
//! The 3MF writer: a core-spec package (3MF Core Specification 1.3) with one object per part,
//! each placed by its build item's transform, in millimeters, with the caller's metadata and
//! an optional PNG thumbnail. Entries are deflated; their times are fixed, so the same input
//! writes the same bytes.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::{WriteError, WriteResult, check_indices};

/// The names 3MF's core specification gives metadata without a namespace.
pub const WELL_KNOWN_METADATA: [&str; 9] = [
    "Title",
    "Designer",
    "Description",
    "Copyright",
    "LicenseTerms",
    "Rating",
    "CreationDate",
    "ModificationDate",
    "Application",
];

/// The identity transform, as a build item writes it.
pub const IDENTITY: [f64; 12] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// One object of a 3MF: its mesh in its own coordinates and where the build places it.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreeMfObject {
    /// The object's name, shown by slicers.
    pub name: String,
    /// Millimeters.
    pub positions: Vec<[f32; 3]>,
    /// Three per triangle, counterclockwise seen from outside.
    pub indices: Vec<u32>,
    /// The build item's transform as 3MF writes it: twelve numbers, a row-major 4×3 matrix that
    /// takes points as row vectors (`[x y z 1] · M`), so the translation is the last three.
    pub transform: [f64; 12],
}

/// A metadata entry of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreeMfMetadata {
    /// One of [`WELL_KNOWN_METADATA`], or `prefix:name` with the prefix among the package's
    /// namespaces.
    pub name: String,
    /// The value, as text.
    pub value: String,
}

/// What a 3MF package holds besides its objects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThreeMfPackage {
    /// The objects, in order; each gets its own build item.
    pub objects: Vec<ThreeMfObject>,
    /// The model's metadata, in order.
    pub metadata: Vec<ThreeMfMetadata>,
    /// XML namespaces that metadata names may use: `(prefix, uri)`.
    pub namespaces: Vec<(String, String)>,
    /// A PNG shown by file browsers and slicers: the package's thumbnail.
    pub thumbnail: Option<Vec<u8>>,
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
"#;

const MODEL_REL: &str = r#" <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
"#;

const THUMBNAIL_REL: &str = r#" <Relationship Target="/Metadata/thumbnail.png" Id="rel1" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail"/>
"#;

/// Text for an XML attribute or element.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn is_xml_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Whether XML 1.0 can hold the text: no control characters but tab, line feed and carriage
/// return, and neither U+FFFE nor U+FFFF (Rust strings hold no surrogates).
fn is_xml_text(s: &str) -> bool {
    s.chars().all(|c| {
        matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{FFFE}' && c != '\u{FFFF}')
    })
}

/// The first character XML 1.0 can't hold, for the error.
fn xml_text(s: &str, what: impl FnOnce() -> String) -> WriteResult<()> {
    if is_xml_text(s) {
        Ok(())
    } else {
        let c = s
            .chars()
            .find(|&c| !is_xml_text(&c.to_string()))
            .unwrap_or('?');
        Err(bad(format!(
            "{} holds U+{:04X}, which XML 1.0 can't hold",
            what(),
            u32::from(c)
        )))
    }
}

fn bad(reason: impl Into<String>) -> WriteError {
    WriteError::Invalid(reason.into())
}

impl ThreeMfPackage {
    fn check(&self) -> WriteResult<()> {
        if self.objects.is_empty() {
            return Err(bad("a 3MF needs at least one object"));
        }
        for o in &self.objects {
            check_indices(&o.positions, &o.indices)?;
            if o.indices.is_empty() {
                return Err(bad(format!("object {:?} has no triangles", o.name)));
            }
            xml_text(&o.name, || format!("the name of object {:?}", o.name))?;
            // The core specification: a triangle's three vertices are distinct.
            if let Some((n, t)) = o
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
                .find(|(_, t)| t[0] == t[1] || t[1] == t[2] || t[0] == t[2])
            {
                return Err(bad(format!(
                    "object {:?}: triangle {n} ({}, {}, {}) repeats a vertex",
                    o.name, t[0], t[1], t[2]
                )));
            }
            if let Some(p) = o.positions.iter().flatten().find(|c| !c.is_finite()) {
                return Err(bad(format!("object {:?} has a position {p}", o.name)));
            }
            if !o.transform.iter().all(|x| x.is_finite()) {
                return Err(bad(format!(
                    "object {:?} has a transform that isn't finite",
                    o.name
                )));
            }
        }
        let mut prefixes = std::collections::HashSet::new();
        for (prefix, uri) in &self.namespaces {
            // XML reserves every prefix that starts with "xml", in any case.
            if !is_xml_name(prefix)
                || prefix.contains('.')
                || prefix.to_ascii_lowercase().starts_with("xml")
                || uri.is_empty()
            {
                return Err(bad(format!("namespace {prefix:?} = {uri:?}")));
            }
            xml_text(uri, || format!("the namespace URI for {prefix:?}"))?;
            if !prefixes.insert(prefix.as_str()) {
                return Err(bad(format!(
                    "namespace prefix {prefix:?} is declared twice"
                )));
            }
        }
        let mut names = std::collections::HashSet::new();
        for m in &self.metadata {
            // The core specification: a metadata name is unique within its model.
            xml_text(&m.value, || format!("metadata {:?}'s value", m.name))?;
            if !names.insert(m.name.as_str()) {
                return Err(bad(format!("metadata {:?} is given twice", m.name)));
            }
            let known = WELL_KNOWN_METADATA.contains(&m.name.as_str());
            let qualified = m.name.split_once(':').is_some_and(|(prefix, local)| {
                is_xml_name(local) && self.namespaces.iter().any(|(p, _)| p == prefix)
            });
            if !known && !qualified {
                return Err(bad(format!(
                    "metadata {:?} is neither a 3MF name nor prefix:name in a declared namespace",
                    m.name
                )));
            }
        }
        if let Some(png) = &self.thumbnail
            && !png.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Err(bad("the thumbnail isn't a PNG"));
        }
        Ok(())
    }

    fn model(&self) -> String {
        let triangles: usize = self.objects.iter().map(|o| o.indices.len() / 3).sum();
        let vertices: usize = self.objects.iter().map(|o| o.positions.len()).sum();
        let mut xml = String::with_capacity(512 + vertices * 48 + triangles * 40);
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"");
        for (prefix, uri) in &self.namespaces {
            let _ = write!(xml, " xmlns:{prefix}=\"{}\"", escape(uri));
        }
        xml.push_str(">\n");
        for m in &self.metadata {
            let _ = writeln!(
                xml,
                " <metadata name=\"{}\">{}</metadata>",
                escape(&m.name),
                escape(&m.value)
            );
        }
        xml.push_str(" <resources>\n");
        for (n, o) in self.objects.iter().enumerate() {
            let _ = writeln!(
                xml,
                "  <object id=\"{}\" type=\"model\" name=\"{}\">\n   <mesh>\n    <vertices>",
                n + 1,
                escape(&o.name)
            );
            for p in &o.positions {
                // Shortest text that reads back to the same f32.
                let _ = writeln!(
                    xml,
                    "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                    p[0], p[1], p[2]
                );
            }
            xml.push_str("    </vertices>\n    <triangles>\n");
            for t in o.indices.as_chunks::<3>().0 {
                let _ = writeln!(
                    xml,
                    "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                    t[0], t[1], t[2]
                );
            }
            xml.push_str("    </triangles>\n   </mesh>\n  </object>\n");
        }
        xml.push_str(" </resources>\n <build>\n");
        for (n, o) in self.objects.iter().enumerate() {
            // Full precision: a placement read back is the placement written.
            let transform: Vec<String> = o.transform.iter().map(|x| format!("{x}")).collect();
            let _ = writeln!(
                xml,
                "  <item objectid=\"{}\" transform=\"{}\"/>",
                n + 1,
                transform.join(" ")
            );
        }
        xml.push_str(" </build>\n</model>\n");
        xml
    }

    /// The package's bytes: a zip of `[Content_Types].xml`, `_rels/.rels`,
    /// `3D/3dmodel.model` and, with a thumbnail, `Metadata/thumbnail.png`.
    pub fn write(&self) -> WriteResult<Vec<u8>> {
        self.check()?;
        let mut types = CONTENT_TYPES.to_owned();
        let mut rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n",
        );
        rels.push_str(MODEL_REL);
        if self.thumbnail.is_some() {
            types.push_str(" <Default Extension=\"png\" ContentType=\"image/png\"/>\n");
            rels.push_str(THUMBNAIL_REL);
        }
        types.push_str("</Types>\n");
        rels.push_str("</Relationships>\n");

        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, bytes: &[u8]| -> WriteResult<()> {
            zip.start_file(name, options)
                .and_then(|()| zip.write_all(bytes).map_err(Into::into))
                .map_err(|e| WriteError::Archive(e.to_string()))
        };
        add("[Content_Types].xml", types.as_bytes())?;
        add("_rels/.rels", rels.as_bytes())?;
        add("3D/3dmodel.model", self.model().as_bytes())?;
        if let Some(png) = &self.thumbnail {
            add("Metadata/thumbnail.png", png)?;
        }
        let cursor = zip
            .finish()
            .map_err(|e| WriteError::Archive(e.to_string()))?;
        Ok(cursor.into_inner())
    }
}
