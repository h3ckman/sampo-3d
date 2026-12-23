// SPDX-License-Identifier: MPL-2.0
//! The manifests of `spec/formats/`: what each JSON file says, checked strictly. A manifest
//! names its format and version first; a reader accepts its own version and older, and refuses
//! a newer one or a field it doesn't know.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::FieldError;
use crate::safetensors::Dtype;

/// The triplane manifest's `format` (`spec/formats/triplane.schema.json`).
pub const TRIPLANE_FORMAT: &str = "sampo3d-triplane";
/// The decoder manifest's `format` (`spec/formats/triplane-decoder.schema.json`).
pub const TRIPLANE_DECODER_FORMAT: &str = "sampo3d-triplane-decoder";
/// The field grid manifest's `format` (`spec/formats/field-grid.schema.json`).
pub const FIELD_GRID_FORMAT: &str = "sampo3d-field-grid";
/// The newest version of each of the three formats this reader knows.
pub const FORMAT_VERSION: u32 = 1;

fn bad(reason: impl Into<String>) -> FieldError {
    FieldError::Manifest(reason.into())
}

/// The manifest in `json`, after checking its format and version.
pub(crate) fn parse<T: DeserializeOwned>(json: &str, format: &str) -> Result<T, FieldError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| bad(format!("not JSON: {e}")))?;
    match value.get("format").and_then(|f| f.as_str()) {
        Some(f) if f == format => {}
        Some(f) => return Err(bad(format!("format {f}, expected {format}"))),
        None => return Err(bad(format!("no format; expected {format}"))),
    }
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if (1..=u64::from(FORMAT_VERSION)).contains(&v) => {}
        Some(v) => {
            return Err(bad(format!(
                "{format} version {v}; this reader knows 1 to {FORMAT_VERSION}"
            )));
        }
        None => return Err(bad(format!("no version for {format}"))),
    }
    serde_json::from_value(value).map_err(|e| bad(format!("{format}: {e}")))
}

/// A manifest file's text, and the bytes of the sidecar its `data.file` names. The name must be
/// a relative path that stays inside the manifest's folder: no root, no `..`, and no link that
/// leads out of it, since a manifest can come from anywhere.
pub fn read_manifest(manifest: &Path) -> Result<(String, Vec<u8>), FieldError> {
    let read = |path: &Path| {
        std::fs::read(path).map_err(|e| FieldError::Io(format!("{}: {e}", path.display())))
    };
    let json = String::from_utf8(read(manifest)?)
        .map_err(|_| bad(format!("{} isn't UTF-8", manifest.display())))?;
    let file = data_file(&json)?;
    let path = sidecar_path(manifest, &file)?;
    let bytes = read(&path)?;
    Ok((json, bytes))
}

/// `file` beside `manifest`, refused unless it stays inside the manifest's folder.
fn sidecar_path(manifest: &Path, file: &str) -> Result<PathBuf, FieldError> {
    let outside = || {
        FieldError::Manifest(format!(
            "data.file {file:?} must be a relative path inside the manifest's folder"
        ))
    };
    let relative = Path::new(file);
    let plain = relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if file.is_empty() || !plain || relative.components().next().is_none() {
        return Err(outside());
    }
    // A bare file name's folder is the current one.
    let folder = match manifest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let path = folder.join(relative);
    // A link inside the folder may still lead out of it.
    let io = |p: &Path, e: std::io::Error| FieldError::Io(format!("{}: {e}", p.display()));
    let real_folder = folder.canonicalize().map_err(|e| io(folder, e))?;
    let real_path = path.canonicalize().map_err(|e| io(&path, e))?;
    if !real_path.starts_with(&real_folder) {
        return Err(outside());
    }
    Ok(real_path)
}

/// A manifest's `data.file`.
fn data_file(json: &str) -> Result<String, FieldError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| bad(format!("not JSON: {e}")))?;
    value
        .pointer("/data/file")
        .and_then(|f| f.as_str())
        .map(str::to_owned)
        .ok_or_else(|| bad("no data.file"))
}

/// `data` in a triplane or grid manifest: one tensor of a safetensors sidecar.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TensorRef {
    #[allow(dead_code)]
    pub file: String,
    pub tensor: String,
}

/// `dtype` in a triplane or grid manifest: F32 or F16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub(crate) enum StoredDtype {
    F32,
    F16,
}

impl StoredDtype {
    pub fn check(self, actual: Dtype, what: &str) -> Result<(), FieldError> {
        let expected = match self {
            StoredDtype::F32 => Dtype::F32,
            StoredDtype::F16 => Dtype::F16,
        };
        if expected == actual {
            Ok(())
        } else {
            Err(FieldError::Mismatch(format!(
                "{what}: the manifest says {expected:?}, the sidecar holds {actual:?}"
            )))
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Sampling {
    pub mode: String,
    pub align_corners: bool,
    pub padding: String,
}

impl Sampling {
    pub fn check(&self) -> Result<(), FieldError> {
        if self.mode == "bilinear" && !self.align_corners && self.padding == "zeros" {
            Ok(())
        } else {
            Err(bad(format!(
                "sampling {self:?}; version 1 knows bilinear, alignCorners false, zeros padding"
            )))
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PlaneManifest {
    pub columns: String,
    pub rows: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TriplaneManifest {
    #[allow(dead_code)]
    pub format: String,
    #[allow(dead_code)]
    pub version: u32,
    pub shape: [usize; 4],
    pub dtype: StoredDtype,
    pub planes: [PlaneManifest; 3],
    pub radius: f64,
    pub sampling: Sampling,
    pub up_axis: String,
    pub data: TensorRef,
    #[serde(default)]
    #[allow(dead_code)]
    pub source: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LayerManifest {
    pub weight: String,
    #[serde(default)]
    pub bias: Option<String>,
    pub inputs: usize,
    pub outputs: usize,
    pub activation: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OutputsManifest {
    pub density: usize,
    pub color: [usize; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MeshingManifest {
    #[serde(default)]
    pub iso_level: Option<f32>,
    #[serde(default)]
    pub resolution: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileRef {
    #[allow(dead_code)]
    pub file: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DecoderManifest {
    #[allow(dead_code)]
    pub format: String,
    #[allow(dead_code)]
    pub version: u32,
    pub feature_reduction: String,
    pub layers: Vec<LayerManifest>,
    pub outputs: OutputsManifest,
    pub density_bias: f32,
    pub density_activation: String,
    pub color_activation: String,
    pub radius: f64,
    #[serde(default)]
    pub meshing: Option<MeshingManifest>,
    #[allow(dead_code)]
    pub data: FileRef,
    #[serde(default)]
    #[allow(dead_code)]
    pub source: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BoundsManifest {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GridManifest {
    #[allow(dead_code)]
    pub format: String,
    #[allow(dead_code)]
    pub version: u32,
    pub quantity: String,
    pub shape: [usize; 3],
    pub dtype: StoredDtype,
    pub bounds: BoundsManifest,
    pub iso_level: f32,
    pub inside: String,
    pub up_axis: String,
    pub data: TensorRef,
    #[serde(default)]
    #[allow(dead_code)]
    pub source: BTreeMap<String, String>,
}

/// Z up, the only axis version 1 knows.
pub(crate) fn check_up_axis(axis: &str) -> Result<(), FieldError> {
    if axis == "z" {
        Ok(())
    } else {
        Err(bad(format!("upAxis {axis}; version 1 knows z")))
    }
}
