// SPDX-License-Identifier: MPL-2.0
//! The readers and writers through UniFFI. A mesh read crosses as an [`FfiReadMesh`], taken a
//! piece of an array at a time: positions, normals and colours as flat `f32` arrays (three or
//! four per vertex), so a large mesh crosses in a few dozen copies, not one per vertex, and
//! never all at once.
//! [`read_mesh_file`] reads from a path, so a binary STL streams from the file rather than
//! crossing as bytes.
use std::fs::File;
use std::sync::{Arc, Mutex, MutexGuard};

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
    /// Keep normals; without them an STL's shared corners are one vertex.
    pub read_normals: bool,
    /// Reduce to at most about this many triangles by vertex clustering.
    pub target_triangles: Option<u64>,
}

/// What a part has besides its arrays.
#[derive(uniffi::Record)]
pub struct FfiPartInfo {
    pub name: Option<String>,
    /// r, g, b, a.
    pub color: Option<Vec<f32>>,
    /// 3MF: the part's build item.
    pub build_item: Option<FfiBuildItem>,
    pub has_normals: bool,
    pub has_colors: bool,
    pub vertex_count: u64,
    pub index_count: u64,
}

/// A 3MF build item: its place in the build and its transform, together.
#[derive(uniffi::Record)]
pub struct FfiBuildItem {
    /// From 0.
    pub index: u64,
    /// Twelve finite numbers (row-major 4×3, points as row vectors), translation in millimeters.
    pub transform: Vec<f64>,
}

/// What a mesh has besides its parts' arrays.
#[derive(uniffi::Record)]
pub struct FfiMeshInfo {
    pub parts: Vec<FfiPartInfo>,
    pub source_unit: FfiUnit,
    /// The file's triangle count when the read reduced the mesh.
    pub reduced_from: Option<u64>,
}

/// A mesh the readers made, handed over a piece at a time: each `take_` call moves up to a
/// number of items off the end of one of a part's arrays and gives the memory back as the array
/// shrinks, so the whole mesh is never on both sides at once. A part that doesn't exist, or an
/// array already taken, gives an empty array.
#[derive(uniffi::Object)]
pub struct FfiReadMesh(Mutex<formats::Mesh>);

impl FfiReadMesh {
    fn mesh(&self) -> MutexGuard<'_, formats::Mesh> {
        // A panic can't leave a mesh half-changed: each call moves one whole array.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn take<T>(&self, part: u64, array: impl FnOnce(&mut formats::Part) -> T) -> Option<T> {
        let mut mesh = self.mesh();
        let part = mesh.parts.get_mut(usize::try_from(part).ok()?)?;
        Some(array(part))
    }
}

#[uniffi::export]
impl FfiReadMesh {
    pub fn info(&self) -> FfiMeshInfo {
        let mesh = self.mesh();
        FfiMeshInfo {
            source_unit: unit_out(mesh.source_unit),
            reduced_from: mesh.reduced_from,
            parts: mesh
                .parts
                .iter()
                .map(|p| FfiPartInfo {
                    name: p.name.clone(),
                    color: p.color.map(|c| c.to_vec()),
                    build_item: p.build_item.map(|i| FfiBuildItem {
                        index: i.index as u64,
                        transform: i.transform.to_vec(),
                    }),
                    has_normals: p.normals.is_some(),
                    has_colors: p.colors.is_some(),
                    vertex_count: p.positions.len() as u64,
                    index_count: p.indices.len() as u64,
                })
                .collect(),
        }
    }

    /// The last `count` positions left, x, y, z each.
    pub fn take_positions(&self, part: u64, count: u64) -> Vec<f32> {
        self.take(part, |p| tail(&mut p.positions, count).into_flattened())
            .unwrap_or_default()
    }

    /// The last `count` normals left, x, y, z each.
    pub fn take_normals(&self, part: u64, count: u64) -> Vec<f32> {
        self.take(part, |p| {
            p.normals.as_mut().map(|n| tail(n, count).into_flattened())
        })
        .flatten()
        .unwrap_or_default()
    }

    /// The last `count` colours left, r, g, b, a each.
    pub fn take_colors(&self, part: u64, count: u64) -> Vec<f32> {
        self.take(part, |p| {
            p.colors.as_mut().map(|c| tail(c, count).into_flattened())
        })
        .flatten()
        .unwrap_or_default()
    }

    /// The last `count` indices left.
    pub fn take_indices(&self, part: u64, count: u64) -> Vec<u32> {
        self.take(part, |p| tail(&mut p.indices, count))
            .unwrap_or_default()
    }
}

/// Moves up to `count` items off the end of `array`, giving back the memory they took.
fn tail<T>(array: &mut Vec<T>, count: u64) -> Vec<T> {
    let keep = array
        .len()
        .saturating_sub(usize::try_from(count).unwrap_or(usize::MAX));
    let taken = array.split_off(keep);
    array.shrink_to_fit();
    taken
}

#[derive(uniffi::Error, Debug)]
pub enum FfiFormatError {
    Malformed { reason: String },
    Empty,
    TooLarge { triangles: u64 },
    Unreadable { reason: String },
}

impl std::fmt::Display for FfiFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FfiFormatError::Malformed { reason } => write!(f, "malformed: {reason}"),
            FfiFormatError::Empty => write!(f, "no surfaces"),
            FfiFormatError::TooLarge { triangles } => write!(f, "{triangles} triangles"),
            FfiFormatError::Unreadable { reason } => write!(f, "unreadable: {reason}"),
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
) -> Result<Arc<FfiReadMesh>, FfiFormatError> {
    let mesh = formats::read(
        &data,
        format_in(format),
        &options_in(options),
        &Bridge(resources),
    )
    .map_err(error_out)?;
    Ok(Arc::new(FfiReadMesh(Mutex::new(mesh))))
}

/// Reads the file at `path` into a mesh in millimetres with Z up. A binary STL streams from the
/// file, so its bytes are never held whole; other formats read the whole file first.
#[uniffi::export]
pub fn read_mesh_file(
    path: String,
    format: FfiFormat,
    options: FfiReadOptions,
    resources: Option<Arc<dyn FfiResources>>,
) -> Result<Arc<FfiReadMesh>, FfiFormatError> {
    let file = File::open(&path).map_err(|e| FfiFormatError::Unreadable {
        reason: e.to_string(),
    })?;
    let mesh = formats::read_from(
        file,
        format_in(format),
        &options_in(options),
        &Bridge(resources),
    )
    .map_err(error_out)?;
    Ok(Arc::new(FfiReadMesh(Mutex::new(mesh))))
}

fn format_in(format: FfiFormat) -> formats::Format {
    match format {
        FfiFormat::Stl => formats::Format::Stl,
        FfiFormat::Obj => formats::Format::Obj,
        FfiFormat::Ply => formats::Format::Ply,
        FfiFormat::ThreeMf => formats::Format::ThreeMf,
        FfiFormat::Gltf => formats::Format::Gltf,
    }
}

fn options_in(options: FfiReadOptions) -> formats::ReadOptions {
    formats::ReadOptions {
        unit: options.unit.map(unit_in),
        up_axis: options.up_axis.map(|a| match a {
            FfiUpAxis::Y => formats::UpAxis::Y,
            FfiUpAxis::Z => formats::UpAxis::Z,
        }),
        maximum_triangles: options.maximum_triangles,
        apply_build_transforms: options.apply_build_transforms,
        read_normals: options.read_normals,
        target_triangles: options.target_triangles,
    }
}

fn error_out(error: formats::FormatError) -> FfiFormatError {
    match error {
        formats::FormatError::Malformed(reason) => FfiFormatError::Malformed { reason },
        formats::FormatError::Empty => FfiFormatError::Empty,
        formats::FormatError::TooLarge(triangles) => FfiFormatError::TooLarge { triangles },
        formats::FormatError::Unreadable(reason) => FfiFormatError::Unreadable { reason },
    }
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
