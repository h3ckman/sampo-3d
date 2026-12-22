// SPDX-License-Identifier: MPL-2.0
//! The readers and writers through UniFFI. Positions, normals and colours cross as flat `f32`
//! arrays (three or four per vertex) so a large mesh crosses in a few copies, not one per
//! vertex.
use std::sync::Arc;

use sampo3d_formats as formats;

uniffi::setup_scaffolding!();

#[derive(uniffi::Enum, Clone, Copy)]
pub enum FfiFormat {
    Stl,
    Obj,
    Ply,
    ThreeMf,
    Gltf,
}

#[derive(uniffi::Enum, Clone, Copy)]
pub enum FfiUnit {
    Micrometers,
    Millimeters,
    Centimeters,
    Meters,
    Inches,
    Feet,
}

#[derive(uniffi::Enum, Clone, Copy)]
pub enum FfiUpAxis {
    Y,
    Z,
}

#[derive(uniffi::Record)]
pub struct FfiReadOptions {
    pub unit: Option<FfiUnit>,
    pub up_axis: Option<FfiUpAxis>,
    pub maximum_triangles: u64,
    /// 3MF: apply each build item's transform to its parts (else it's only beside them).
    pub apply_build_transforms: bool,
}

#[derive(uniffi::Record)]
pub struct FfiPart {
    pub name: Option<String>,
    /// x, y, z per vertex.
    pub positions: Vec<f32>,
    pub normals: Option<Vec<f32>>,
    /// r, g, b, a per vertex.
    pub colors: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub color: Option<Vec<f32>>,
    /// 3MF: the part's build item.
    pub build_item: Option<FfiBuildItem>,
}

/// A 3MF build item: its place in the build and its transform, together.
#[derive(uniffi::Record)]
pub struct FfiBuildItem {
    /// From 0.
    pub index: u64,
    /// Twelve finite numbers (row-major 4×3, points as row vectors), translation in millimeters.
    pub transform: Vec<f64>,
}

#[derive(uniffi::Record)]
pub struct FfiMesh {
    pub parts: Vec<FfiPart>,
    pub source_unit: FfiUnit,
}

#[derive(uniffi::Error, Debug)]
pub enum FfiFormatError {
    Malformed { reason: String },
    Empty,
    TooLarge { triangles: u64 },
}

impl std::fmt::Display for FfiFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiFormatError::Malformed { reason } => write!(f, "malformed: {reason}"),
            FfiFormatError::Empty => write!(f, "no surfaces"),
            FfiFormatError::TooLarge { triangles } => write!(f, "{triangles} triangles"),
        }
    }
}

/// Files a format refers to by name, loaded by the platform.
#[uniffi::export(with_foreign)]
pub trait FfiResources: Send + Sync {
    fn load(&self, name: String) -> Option<Vec<u8>>;
}

struct Bridge(Option<Arc<dyn FfiResources>>);

impl formats::Resources for Bridge {
    fn load(&self, name: &str) -> Option<Vec<u8>> {
        self.0.as_ref()?.load(name.to_string())
    }
}

fn unit_in(unit: FfiUnit) -> formats::Unit {
    match unit {
        FfiUnit::Micrometers => formats::Unit::Micrometers,
        FfiUnit::Millimeters => formats::Unit::Millimeters,
        FfiUnit::Centimeters => formats::Unit::Centimeters,
        FfiUnit::Meters => formats::Unit::Meters,
        FfiUnit::Inches => formats::Unit::Inches,
        FfiUnit::Feet => formats::Unit::Feet,
    }
}

fn unit_out(unit: formats::Unit) -> FfiUnit {
    match unit {
        formats::Unit::Micrometers => FfiUnit::Micrometers,
        formats::Unit::Millimeters => FfiUnit::Millimeters,
        formats::Unit::Centimeters => FfiUnit::Centimeters,
        formats::Unit::Meters => FfiUnit::Meters,
        formats::Unit::Inches => FfiUnit::Inches,
        formats::Unit::Feet => FfiUnit::Feet,
    }
}

/// Reads a file's bytes into a mesh in millimetres with Z up.
#[uniffi::export]
pub fn read_mesh(
    data: Vec<u8>,
    format: FfiFormat,
    options: FfiReadOptions,
    resources: Option<Arc<dyn FfiResources>>,
) -> Result<FfiMesh, FfiFormatError> {
    let format = match format {
        FfiFormat::Stl => formats::Format::Stl,
        FfiFormat::Obj => formats::Format::Obj,
        FfiFormat::Ply => formats::Format::Ply,
        FfiFormat::ThreeMf => formats::Format::ThreeMf,
        FfiFormat::Gltf => formats::Format::Gltf,
    };
    let options = formats::ReadOptions {
        unit: options.unit.map(unit_in),
        up_axis: options.up_axis.map(|a| match a {
            FfiUpAxis::Y => formats::UpAxis::Y,
            FfiUpAxis::Z => formats::UpAxis::Z,
        }),
        maximum_triangles: options.maximum_triangles,
        apply_build_transforms: options.apply_build_transforms,
    };
    let mesh = formats::read(&data, format, &options, &Bridge(resources)).map_err(|e| match e {
        formats::FormatError::Malformed(reason) => FfiFormatError::Malformed { reason },
        formats::FormatError::Empty => FfiFormatError::Empty,
        formats::FormatError::TooLarge(triangles) => FfiFormatError::TooLarge { triangles },
    })?;
    Ok(FfiMesh {
        source_unit: unit_out(mesh.source_unit),
        parts: mesh
            .parts
            .into_iter()
            .map(|p| FfiPart {
                name: p.name,
                positions: p.positions.into_iter().flatten().collect(),
                normals: p.normals.map(|n| n.into_iter().flatten().collect()),
                colors: p.colors.map(|c| c.into_iter().flatten().collect()),
                indices: p.indices,
                color: p.color.map(|c| c.to_vec()),
                build_item: p.build_item.map(|i| FfiBuildItem {
                    index: i.index as u64,
                    transform: i.transform.to_vec(),
                }),
            })
            .collect(),
    })
}

/// Why a mesh couldn't be written.
#[derive(uniffi::Error, Debug, Clone, PartialEq)]
pub enum FfiWriteError {
    BadIndices { reason: String },
    TooLarge { triangles: u64 },
    Invalid { reason: String },
    Archive { reason: String },
}

impl std::error::Error for FfiWriteError {}

impl std::fmt::Display for FfiWriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiWriteError::BadIndices { reason } => write!(f, "bad indices: {reason}"),
            FfiWriteError::TooLarge { triangles } => write!(f, "{triangles} triangles"),
            FfiWriteError::Invalid { reason } => write!(f, "invalid: {reason}"),
            FfiWriteError::Archive { reason } => write!(f, "archive: {reason}"),
        }
    }
}

impl From<formats::WriteError> for FfiWriteError {
    fn from(e: formats::WriteError) -> FfiWriteError {
        match e {
            formats::WriteError::BadIndices(reason) => FfiWriteError::BadIndices { reason },
            formats::WriteError::TooLarge(triangles) => FfiWriteError::TooLarge { triangles },
            formats::WriteError::Invalid(reason) => FfiWriteError::Invalid { reason },
            formats::WriteError::Archive(reason) => FfiWriteError::Archive { reason },
        }
    }
}

fn points(flat: &[f32]) -> Result<Vec<[f32; 3]>, FfiWriteError> {
    if !flat.len().is_multiple_of(3) {
        return Err(FfiWriteError::BadIndices {
            reason: format!(
                "{} position numbers is not a whole number of points",
                flat.len()
            ),
        });
    }
    Ok(flat
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| [p[0], p[1], p[2]])
        .collect())
}

/// Binary STL: x, y, z per position (millimeters), three indices per triangle, and the
/// 80-byte header's text.
#[uniffi::export]
pub fn write_stl(
    positions: Vec<f32>,
    indices: Vec<u32>,
    header: String,
) -> Result<Vec<u8>, FfiWriteError> {
    Ok(formats::write_stl(&points(&positions)?, &indices, &header)?)
}

/// One object of a 3MF.
#[derive(uniffi::Record)]
pub struct FfiThreeMfObject {
    pub name: String,
    /// x, y, z per position, millimeters.
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    /// Twelve numbers, row-major 4×3, points as row vectors.
    pub transform: Vec<f64>,
}

/// A metadata entry of a 3MF's model.
#[derive(uniffi::Record)]
pub struct FfiThreeMfMetadata {
    pub name: String,
    pub value: String,
}

/// An XML namespace for metadata names.
#[derive(uniffi::Record)]
pub struct FfiThreeMfNamespace {
    pub prefix: String,
    pub uri: String,
}

/// A 3MF package's contents.
#[derive(uniffi::Record)]
pub struct FfiThreeMfPackage {
    pub objects: Vec<FfiThreeMfObject>,
    pub metadata: Vec<FfiThreeMfMetadata>,
    pub namespaces: Vec<FfiThreeMfNamespace>,
    /// A PNG.
    pub thumbnail: Option<Vec<u8>>,
}

/// A 3MF package's bytes.
#[uniffi::export]
pub fn write_3mf(package: FfiThreeMfPackage) -> Result<Vec<u8>, FfiWriteError> {
    let objects = package
        .objects
        .into_iter()
        .map(|o| {
            let transform = <[f64; 12]>::try_from(o.transform.as_slice()).map_err(|_| {
                FfiWriteError::Invalid {
                    reason: format!(
                        "object {:?}: a transform has twelve numbers, not {}",
                        o.name,
                        o.transform.len()
                    ),
                }
            })?;
            Ok(formats::ThreeMfObject {
                positions: points(&o.positions)?,
                name: o.name,
                indices: o.indices,
                transform,
            })
        })
        .collect::<Result<Vec<_>, FfiWriteError>>()?;
    let package = formats::ThreeMfPackage {
        objects,
        metadata: package
            .metadata
            .into_iter()
            .map(|m| formats::ThreeMfMetadata {
                name: m.name,
                value: m.value,
            })
            .collect(),
        namespaces: package
            .namespaces
            .into_iter()
            .map(|n| (n.prefix, n.uri))
            .collect(),
        thumbnail: package.thumbnail,
    };
    Ok(package.write()?)
}
