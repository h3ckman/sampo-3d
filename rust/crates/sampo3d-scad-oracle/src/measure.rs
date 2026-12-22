// SPDX-License-Identifier: MPL-2.0
//! Reading one mesh file and measuring it.

use std::fmt;
use std::path::Path;

use sampo3d_formats::{Format, FormatError, NoResources, ReadOptions};
use sampo3d_mesh::{Mesh, MeshError, Stats};
use serde_json::{Value, json};

/// What the oracle records about one mesh file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Measure {
    /// The format the file was read as.
    pub format: Format,
    /// The parts the file holds (one for an STL; a 3MF's build items).
    pub parts: usize,
    /// Vertices once exactly equal positions are welded.
    pub vertices: usize,
    /// Volume, area, bounds, pieces, triangles and watertightness of every part together,
    /// welded.
    pub stats: Stats,
}

/// Why a file couldn't be measured.
#[derive(Debug)]
pub(crate) enum MeasureError {
    /// The file couldn't be read from disk.
    Io(std::io::Error),
    /// The file's extension names no format the readers know.
    UnknownFormat(String),
    /// The reader refused the bytes.
    Read(FormatError),
    /// A part's indices don't make triangles.
    Mesh(MeshError),
}

impl fmt::Display for MeasureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeasureError::Io(error) => write!(f, "can't read the file: {error}"),
            MeasureError::UnknownFormat(extension) => {
                write!(f, "no reader for the extension {extension:?}")
            }
            MeasureError::Read(error) => write!(f, "not a readable mesh: {error}"),
            MeasureError::Mesh(error) => write!(f, "not a triangle mesh: {error}"),
        }
    }
}

impl std::error::Error for MeasureError {}

/// Reads the file at `path`, its format from its extension, and measures it.
pub(crate) fn measure_file(path: &Path) -> Result<Measure, MeasureError> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let format = Format::from_extension(extension)
        .ok_or_else(|| MeasureError::UnknownFormat(extension.to_owned()))?;
    let bytes = std::fs::read(path).map_err(MeasureError::Io)?;
    measure_bytes(&bytes, format)
}

/// Reads `bytes` as `format` and measures every part together, welded, so triangles that share
/// a corner by position share it by index and pieces are counted as connected surfaces.
pub(crate) fn measure_bytes(bytes: &[u8], format: Format) -> Result<Measure, MeasureError> {
    let read = sampo3d_formats::read(bytes, format, &ReadOptions::default(), &NoResources)
        .map_err(MeasureError::Read)?;
    let mut combined = Mesh::default();
    for part in &read.parts {
        let mesh =
            Mesh::from_flat(part.positions.clone(), &part.indices).map_err(MeasureError::Mesh)?;
        combined.append(&mesh);
    }
    let welded = combined.welded();
    Ok(Measure {
        format,
        parts: read.parts.len(),
        vertices: welded.positions.len(),
        stats: welded.stats(),
    })
}

/// The JSON the oracle stores: cubic and square millimetres, millimetres for the bounds.
pub(crate) fn to_json(measure: &Measure) -> Value {
    let stats = &measure.stats;
    json!({
        "format": format_name(measure.format),
        "parts": measure.parts,
        "triangles": stats.triangles,
        "vertices": measure.vertices,
        "volume": stats.volume,
        "surface": stats.area,
        "bounds": stats.bounds.map(|b| json!({ "min": b.min.map(shortest), "max": b.max.map(shortest) })),
        "pieces": stats.pieces,
        "watertight": stats.watertight,
    })
}

/// The `f64` nearest the shortest decimal that reads back as `value`, so a position stored as
/// `f32` 101.6 prints as 101.6, not as its exact binary value 101.59999847….
fn shortest(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Stl => "stl",
        Format::Obj => "obj",
        Format::Ply => "ply",
        Format::ThreeMf => "3mf",
        Format::Gltf => "gltf",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ASCII STL of these triangles, each with its own three corners, as STL writes them.
    fn ascii_stl(triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
        let mut text = String::from("solid test\n");
        for t in triangles {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for p in t {
                text.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            text.push_str("endloop\nendfacet\n");
        }
        text.push_str("endsolid test\n");
        text.into_bytes()
    }

    /// The twelve triangles of an axis-aligned box, wound outward.
    fn box_triangles(min: [f32; 3], max: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
        let mesh = Mesh::axis_box(min, max);
        mesh.triangles
            .iter()
            .map(|t| t.map(|i| mesh.positions[i as usize]))
            .collect()
    }

    /// Whether `a` is `b` but for rounding in the sums.
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs().max(1.0)
    }

    #[test]
    fn a_2_by_2_by_2_cube_has_volume_8_and_area_24() {
        let stl = ascii_stl(&box_triangles([0.0; 3], [2.0; 3]));
        let measure = measure_bytes(&stl, Format::Stl).unwrap();
        assert!(close(measure.stats.volume, 8.0), "{}", measure.stats.volume);
        assert!(close(measure.stats.area, 24.0), "{}", measure.stats.area);
        assert_eq!(measure.stats.pieces, 1);
        assert!(measure.stats.watertight);
    }

    #[test]
    fn an_stl_s_loose_corners_are_welded_into_one_closed_piece() {
        let stl = ascii_stl(&box_triangles([0.0; 3], [1.0; 3]));
        let measure = measure_bytes(&stl, Format::Stl).unwrap();
        assert_eq!(measure.vertices, 8);
        assert_eq!(measure.stats.triangles, 12);
        assert!(measure.stats.watertight);
    }

    #[test]
    fn two_separate_cubes_are_two_pieces_and_their_volumes_add() {
        let mut triangles = box_triangles([0.0; 3], [1.0; 3]);
        triangles.extend(box_triangles([5.0, 0.0, 0.0], [7.0, 2.0, 2.0]));
        let measure = measure_bytes(&ascii_stl(&triangles), Format::Stl).unwrap();
        assert_eq!(measure.stats.pieces, 2);
        assert!(close(measure.stats.volume, 9.0), "{}", measure.stats.volume);
        let bounds = measure.stats.bounds.unwrap();
        assert_eq!(bounds.min, [0.0, 0.0, 0.0]);
        assert_eq!(bounds.max, [7.0, 2.0, 2.0]);
    }

    #[test]
    fn a_cube_wound_inside_out_has_negative_volume() {
        let triangles: Vec<_> = box_triangles([0.0; 3], [3.0; 3])
            .into_iter()
            .map(|[a, b, c]| [a, c, b])
            .collect();
        let measure = measure_bytes(&ascii_stl(&triangles), Format::Stl).unwrap();
        assert!(
            close(measure.stats.volume, -27.0),
            "{}",
            measure.stats.volume
        );
    }

    #[test]
    fn a_file_without_triangles_is_an_error_not_a_panic() {
        let error = measure_bytes(b"solid empty\nendsolid empty\n", Format::Stl).unwrap_err();
        assert!(matches!(error, MeasureError::Read(_)), "{error}");
    }

    #[test]
    fn garbage_bytes_are_an_error_not_a_panic() {
        for format in [Format::Stl, Format::ThreeMf] {
            assert!(measure_bytes(b"\x00\x01 not a mesh", format).is_err());
        }
    }

    #[test]
    fn an_unknown_extension_is_named_in_the_error() {
        let error = measure_file(Path::new("model.scad")).unwrap_err();
        assert_eq!(error.to_string(), "no reader for the extension \"scad\"");
    }

    #[test]
    fn the_json_names_every_measure() {
        let stl = ascii_stl(&box_triangles([0.0; 3], [2.0; 3]));
        let json = to_json(&measure_bytes(&stl, Format::Stl).unwrap());
        assert_eq!(json["format"], "stl");
        assert!(close(json["volume"].as_f64().unwrap(), 8.0));
        assert!(close(json["surface"].as_f64().unwrap(), 24.0));
        assert_eq!(json["pieces"], 1);
        assert_eq!(json["bounds"]["max"], json!([2.0, 2.0, 2.0]));
        assert_eq!(json["watertight"], true);
    }

    #[test]
    fn bounds_print_as_the_decimals_the_file_holds() {
        let stl = ascii_stl(&box_triangles([0.1, -25.4, 0.0], [101.6, 50.8, 1e-3]));
        let json = to_json(&measure_bytes(&stl, Format::Stl).unwrap());
        assert_eq!(json["bounds"]["min"], json!([0.1, -25.4, 0.0]));
        assert_eq!(json["bounds"]["max"], json!([101.6, 50.8, 0.001]));
    }
}
