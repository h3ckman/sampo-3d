// SPDX-License-Identifier: MPL-2.0
//! The readers through UniFFI. Positions, normals and colours cross as flat `f32` arrays
//! (three or four per vertex) so a large mesh crosses in a few copies, not one per vertex.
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
            })
            .collect(),
    })
}
