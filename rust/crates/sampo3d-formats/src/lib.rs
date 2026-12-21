// SPDX-License-Identifier: MPL-2.0
//! Reads common 3D files into one mesh type, in millimeters with Z up.
//!
//! Printing formats (STL, OBJ, PLY, 3MF) are millimeters and Z up unless the file says
//! otherwise (3MF's `unit`); glTF is meters and Y up. [`ReadOptions`] overrides either and sets
//! a triangle budget so a huge file fails before memory is spent. The readers only turn bytes
//! into a mesh: choosing files is the platform's job, and files a format refers to (an OBJ's
//! MTL library, a glTF's buffers) come through a [`Resources`] callback.
//!
//! The behavior is Sampo3D's spec (`docs/spec.md`, "Formats"); the fixtures and expected
//! values in `spec/formats` are the conformance suite every implementation passes.
//!
//! **3MF build items:** each part read from a 3MF carries its [`BuildItem`] (its place in the
//! build and its transform), so an item made of several parts can be put back together, and
//! [`ReadOptions::apply_build_transforms`] can leave the transforms out of the positions to
//! reopen a plate with each item's placement apart from its mesh.
//!
//! **Writers:** [`write_stl`] writes binary STL with the caller's header; [`ThreeMfPackage`]
//! writes a 3MF of several objects, each placed by its own transform, in millimeters, with the
//! caller's metadata and an optional thumbnail. Both read back through [`read`].
//!
//! ```
//! use sampo3d_formats::{Format, NoResources, ReadOptions, read, write_stl};
//!
//! let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
//! let indices = [0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2];
//! let bytes = write_stl(&positions, &indices, "Thingforge part").unwrap();
//! assert_eq!(bytes.len(), 84 + 4 * 50);
//! let back = read(&bytes, Format::Stl, &ReadOptions::default(), &NoResources).unwrap();
//! assert_eq!(back.triangle_count(), 4);
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod gltf;
mod obj;
mod ply;
mod stl;
mod threemf;
mod threemf_write;

pub use threemf_write::{
    IDENTITY, ThreeMfMetadata, ThreeMfObject, ThreeMfPackage, WELL_KNOWN_METADATA,
};

use std::fmt;

/// The formats these readers handle. USD is read by the platform (Model I/O on Apple).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// STL, binary or ASCII.
    Stl,
    /// Wavefront OBJ.
    Obj,
    /// PLY, binary or ASCII.
    Ply,
    /// 3MF.
    ThreeMf,
    /// glTF 2.0, JSON (`.gltf`) or binary (`.glb`).
    Gltf,
}

impl Format {
    /// The format for a file extension (any case), or `None`.
    pub fn from_extension(extension: &str) -> Option<Format> {
        match extension.to_ascii_lowercase().as_str() {
            "stl" => Some(Format::Stl),
            "obj" => Some(Format::Obj),
            "ply" => Some(Format::Ply),
            "3mf" => Some(Format::ThreeMf),
            "gltf" | "glb" => Some(Format::Gltf),
            _ => None,
        }
    }
}

/// A length unit, as files state them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    /// Micrometers.
    Micrometers,
    /// Millimeters.
    Millimeters,
    /// Centimeters.
    Centimeters,
    /// Meters.
    Meters,
    /// Inches.
    Inches,
    /// Feet.
    Feet,
}

impl Unit {
    /// Millimeters per unit.
    pub fn millimeters(self) -> f32 {
        match self {
            Unit::Micrometers => 0.001,
            Unit::Millimeters => 1.0,
            Unit::Centimeters => 10.0,
            Unit::Meters => 1000.0,
            Unit::Inches => 25.4,
            Unit::Feet => 304.8,
        }
    }

    /// Millimeters per unit in `f64`, exactly as written (25.4, not `f32`'s 25.3999996…): for
    /// numbers read in `f64`, such as a 3MF build item's translation.
    pub fn millimeters_f64(self) -> f64 {
        match self {
            Unit::Micrometers => 0.001,
            Unit::Millimeters => 1.0,
            Unit::Centimeters => 10.0,
            Unit::Meters => 1000.0,
            Unit::Inches => 25.4,
            Unit::Feet => 304.8,
        }
    }
}

/// Which axis a file treats as up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpAxis {
    /// Y is up, as in glTF.
    Y,
    /// Z is up, as in printing formats.
    Z,
}

/// How to read a file when it doesn't say, or when the caller knows better.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReadOptions {
    /// Overrides the format's default unit and anything the file states.
    pub unit: Option<Unit>,
    /// Overrides the format's default up axis.
    pub up_axis: Option<UpAxis>,
    /// The most triangles to read.
    pub maximum_triangles: u64,
    /// 3MF only: whether each build item's transform is applied to its parts' positions (the
    /// default) or left beside them in [`Part::build_item`], so the parts stay in their object's
    /// own coordinates (with any component transforms inside the item applied) and a plate can
    /// be reopened with each item's placement apart from its mesh. A transform that mirrors is
    /// reflected in the winding only when applied; left beside the parts, the triangles keep
    /// the object's winding, and a caller that applies a mirroring transform flips them itself.
    pub apply_build_transforms: bool,
}

impl Default for ReadOptions {
    fn default() -> Self {
        ReadOptions {
            unit: None,
            up_axis: None,
            maximum_triangles: 20_000_000,
            apply_build_transforms: true,
        }
    }
}

/// One part of a file: an STL, an OBJ group, a mesh object of a 3MF build item (an item made of
/// components gives one part per component's mesh), a glTF primitive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// The part's name in the file, when it has one.
    pub name: Option<String>,
    /// Millimeters, Z up.
    pub positions: Vec<[f32; 3]>,
    /// One unit normal per position, when the file has them.
    pub normals: Option<Vec<[f32; 3]>>,
    /// One linear RGBA color per position, when the file has them.
    pub colors: Option<Vec<[f32; 4]>>,
    /// Three indices per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    /// The part's linear RGBA color from its material.
    pub color: Option<[f32; 4]>,
    /// 3MF only: the build item the part belongs to. An item made of components (the
    /// Production extension's `p:path` parts, as slicers write projects) gives several parts with
    /// the same item; group by [`BuildItem::index`] to get the item back as one object.
    pub build_item: Option<BuildItem>,
}

/// A 3MF build item: one object placed on the plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildItem {
    /// Its place in the file's `<build>`, from 0.
    pub index: usize,
    /// Its transform as 3MF writes it: twelve numbers, a row-major 4×3 matrix that takes points
    /// as row vectors (`[x y z 1] · M`), the translation (the last three) in millimeters. Applied
    /// to the part's positions unless [`ReadOptions::apply_build_transforms`] is false.
    pub transform: [f64; 12],
}

impl Part {
    /// The number of triangles.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// A mesh read from a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// The parts, in the file's order.
    pub parts: Vec<Part>,
    /// The unit the file was written in (values are converted to millimeters).
    pub source_unit: Unit,
    /// The format the mesh was read from.
    pub format: Format,
}

impl Mesh {
    /// The number of triangles in every part.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(Part::triangle_count).sum()
    }

    /// The box around every position, or `None` for an empty mesh.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut points = self.parts.iter().flat_map(|p| p.positions.iter());
        let first = *points.next()?;
        Some(points.fold((first, first), |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
            )
        }))
    }
}

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// The file isn't valid in its format; the reason says where.
    Malformed(String),
    /// The file has no triangles.
    Empty,
    /// More triangles than [`ReadOptions::maximum_triangles`].
    TooLarge(u64),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::Malformed(reason) => write!(f, "malformed: {reason}"),
            FormatError::Empty => write!(f, "no surfaces"),
            FormatError::TooLarge(count) => write!(f, "{count} triangles is too many"),
        }
    }
}

impl std::error::Error for FormatError {}

/// A reader's result.
pub type Result<T> = std::result::Result<T, FormatError>;

pub(crate) fn malformed<T>(reason: impl Into<String>) -> Result<T> {
    Err(FormatError::Malformed(reason.into()))
}

/// Why a mesh couldn't be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// The index count isn't a multiple of three, or an index points past the positions.
    BadIndices(String),
    /// More triangles than the format holds.
    TooLarge(u64),
    /// The input breaks a rule of the format; the reason says which.
    Invalid(String),
    /// The zip archive couldn't be written.
    Archive(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::BadIndices(reason) => write!(f, "bad indices: {reason}"),
            WriteError::TooLarge(count) => write!(f, "{count} triangles is too many"),
            WriteError::Invalid(reason) => write!(f, "invalid: {reason}"),
            WriteError::Archive(reason) => write!(f, "archive: {reason}"),
        }
    }
}

impl std::error::Error for WriteError {}

/// A writer's result.
pub type WriteResult<T> = std::result::Result<T, WriteError>;

/// Three indices per triangle, each pointing at a position.
pub(crate) fn check_indices(positions: &[[f32; 3]], indices: &[u32]) -> WriteResult<()> {
    if !indices.len().is_multiple_of(3) {
        return Err(WriteError::BadIndices(format!(
            "{} indices is not a whole number of triangles",
            indices.len()
        )));
    }
    if let Some(i) = indices.iter().find(|&&i| i as usize >= positions.len()) {
        return Err(WriteError::BadIndices(format!(
            "index {i} is past the last of {} positions",
            positions.len()
        )));
    }
    Ok(())
}

/// Binary STL of one mesh: millimeters (STL has no units; slicers assume them), facet normals
/// from the winding, and `header` as the 80-byte header (cut at a character boundary; a header
/// starting "solid", which some readers take for ASCII, is written after "binary ").
pub fn write_stl(positions: &[[f32; 3]], indices: &[u32], header: &str) -> WriteResult<Vec<u8>> {
    stl::write(positions, indices, header)
}

/// Files a format refers to by name (an OBJ's MTL library, a glTF's `.bin` buffers).
pub trait Resources {
    /// The bytes of the file with this name, or `None` if there's no such file.
    fn load(&self, name: &str) -> Option<Vec<u8>>;
}

/// No neighbouring files.
pub struct NoResources;

impl Resources for NoResources {
    fn load(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Reads a file's bytes.
pub fn read(
    data: &[u8],
    format: Format,
    options: &ReadOptions,
    resources: &dyn Resources,
) -> Result<Mesh> {
    let mesh = match format {
        Format::Stl => stl::read(data, options)?,
        Format::Obj => obj::read(data, options, resources)?,
        Format::Ply => ply::read(data, options)?,
        Format::ThreeMf => threemf::read(data, options)?,
        Format::Gltf => gltf::read(data, options, resources)?,
    };
    if mesh.parts.is_empty() || mesh.triangle_count() == 0 {
        return Err(FormatError::Empty);
    }
    Ok(mesh)
}

// MARK: Shared helpers

pub(crate) fn convert(p: [f32; 3], scale: f32, up: UpAxis) -> [f32; 3] {
    match up {
        UpAxis::Z => [p[0] * scale, p[1] * scale, p[2] * scale],
        UpAxis::Y => [p[0] * scale, -p[2] * scale, p[1] * scale],
    }
}

pub(crate) fn convert_normal(n: [f32; 3], up: UpAxis) -> [f32; 3] {
    match up {
        UpAxis::Z => n,
        UpAxis::Y => [n[0], -n[2], n[1]],
    }
}

pub(crate) fn check(triangles: u64, options: &ReadOptions) -> Result<()> {
    if triangles > options.maximum_triangles {
        return Err(FormatError::TooLarge(triangles));
    }
    Ok(())
}

pub(crate) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn normalize(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        v
    }
}

/// The unit normal of a triangle, or zero when it's degenerate.
pub(crate) fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = sub(b, a);
    let v = sub(c, a);
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        [n[0] / length, n[1] / length, n[2] / length]
    } else {
        [0.0; 3]
    }
}

/// An sRGB-encoded component to linear.
pub(crate) fn linear_from_srgb(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Unshared triangles with flat normals, dropping any with a non-finite corner.
pub(crate) fn flat_part(name: Option<String>, triangles: &[[f32; 3]]) -> Part {
    let mut positions = Vec::with_capacity(triangles.len());
    let mut normals = Vec::with_capacity(triangles.len());
    for t in triangles.as_chunks::<3>().0 {
        if t.iter().flatten().any(|v| !v.is_finite()) {
            continue;
        }
        let n = face_normal(t[0], t[1], t[2]);
        positions.extend_from_slice(t);
        normals.extend_from_slice(&[n, n, n]);
    }
    let indices = (0..positions.len() as u32).collect();
    Part {
        name,
        positions,
        normals: Some(normals),
        indices,
        ..Part::default()
    }
}

/// Little- or big-endian numbers from bytes.
pub(crate) struct Bytes<'a> {
    pub data: &'a [u8],
    pub offset: usize,
}

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8], offset: usize) -> Self {
        Bytes { data, offset }
    }

    pub fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.offset.checked_add(N).filter(|&e| e <= self.data.len());
        let Some(end) = end else {
            return malformed("unexpected end of file");
        };
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.offset..end]);
        self.offset = end;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        match self.offset.checked_add(n).filter(|&e| e <= self.data.len()) {
            Some(end) => {
                self.offset = end;
                Ok(())
            }
            None => malformed("unexpected end of file"),
        }
    }

    pub fn u32_le(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    pub fn f32_le(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.take()?))
    }
}
