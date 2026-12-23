// SPDX-License-Identifier: MPL-2.0
//! What a build makes (named meshes and their measures), and what a preview draws while values
//! are being edited.

use sampo3d_mesh::{Bounds, Mesh, Stats};
use serde::Serialize;
use serde_json::Value;

use crate::finding::Finding;

/// One named mesh; its id is one of the manifest's `outputs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub mesh: Mesh,
}

impl Part {
    pub fn stats(&self) -> Stats {
        self.mesh.stats()
    }
}

/// A build's parts, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub parts: Vec<Part>,
}

impl Parts {
    pub fn new() -> Parts {
        Parts::default()
    }

    /// One part.
    pub fn one(id: impl Into<String>, mesh: Mesh) -> Parts {
        Parts::new().with(id, mesh)
    }

    /// These parts and one more.
    pub fn with(mut self, id: impl Into<String>, mesh: Mesh) -> Parts {
        self.push(id, mesh);
        self
    }

    pub fn push(&mut self, id: impl Into<String>, mesh: Mesh) {
        self.parts.push(Part {
            id: id.into(),
            mesh,
        });
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Part> {
        self.parts.iter()
    }

    /// The measures of every part together: volumes and areas summed, bounds joined, pieces
    /// counted across parts, watertight when every part is.
    pub fn stats(&self) -> Stats {
        let mut all = Mesh::default();
        for part in &self.parts {
            all.append(&part.mesh);
        }
        let mut stats = all.stats();
        stats.watertight =
            !self.parts.is_empty() && self.parts.iter().all(|p| p.mesh.is_watertight());
        stats
    }
}

/// Why a build made nothing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum BuildError {
    /// The values or the generator's own check found errors (all findings, warnings too).
    Invalid {
        findings: Vec<Finding>,
    },
    /// The context's cancellation flag was set.
    Cancelled,
    UnknownGenerator {
        id: String,
    },
    /// The geometry failed, with a finding to show.
    Failed {
        finding: Finding,
    },
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::Invalid { findings } => {
                let keys: Vec<&str> = findings.iter().map(|f| f.key.as_str()).collect();
                write!(f, "invalid values: {}", keys.join(", "))
            }
            BuildError::Cancelled => write!(f, "cancelled"),
            BuildError::UnknownGenerator { id } => write!(f, "no generator {id}"),
            BuildError::Failed { finding } => write!(f, "build failed: {}", finding.key),
        }
    }
}

impl std::error::Error for BuildError {}

/// A finished build: its parts, the check's warnings, and the filled values a saved run records.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub parts: Parts,
    pub findings: Vec<Finding>,
    pub values: Value,
}

/// What a generator draws while its values are being edited ([`crate::Build::preview`]). Only an
/// exact build is ever saved, printed or exported: nothing turns a [`PreviewPart`] into a
/// [`Part`], and nothing writes one to a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    /// Each output's pieces (a plate, each letter) as separate closed shells that may touch or
    /// overlap, without the booleans that join them: for the screen only. Their box matches the
    /// exact build's, as [`crate::Build::preview`] requires of the generator.
    Separate(Vec<PreviewPart>),
    /// The exact parts: this generator has no faster preview, so what it draws while editing is
    /// what Save builds.
    Exact(Parts),
}

impl Preview {
    /// The box around everything it draws; `None` when it draws nothing.
    pub fn bounds(&self) -> Option<Bounds> {
        let meshes: Vec<&Mesh> = match self {
            Preview::Separate(parts) => parts.iter().map(|p| &p.mesh).collect(),
            Preview::Exact(parts) => parts.iter().map(|p| &p.mesh).collect(),
        };
        meshes
            .into_iter()
            .filter_map(Mesh::bounds)
            .reduce(|a, b| a.union(&b))
    }
}

/// One output as a preview draws it: its pieces appended into one mesh as separate shells, in
/// the output's own coordinates. Not a [`Part`]: its shells overlap, so it isn't one solid, and
/// it's never saved.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewPart {
    /// One of the manifest's `outputs`, the one this previews: its title and color are that
    /// output's.
    pub id: String,
    /// The output's pieces (a plate, each letter) appended into one mesh, in millimeters, Z up:
    /// closed shells that may touch or overlap, so not one solid. Drawn, never written.
    pub mesh: Mesh,
}

impl PreviewPart {
    /// The output `id`, drawn as `pieces`, appended without joining them.
    pub fn new<'a>(
        id: impl Into<String>,
        pieces: impl IntoIterator<Item = &'a Mesh>,
    ) -> PreviewPart {
        let mut mesh = Mesh::default();
        for piece in pieces {
            mesh.append(piece);
        }
        PreviewPart {
            id: id.into(),
            mesh,
        }
    }
}

/// A finished preview: what to draw, the check's warnings (with `parts.larger_than_bed` from its
/// bounds, as a build adds it), the bounds and the filled values.
#[derive(Clone, Debug, PartialEq)]
pub struct Previewed {
    pub preview: Preview,
    pub findings: Vec<Finding>,
    /// The box around the preview's own meshes ([`Preview::bounds`]), which
    /// `parts.larger_than_bed` is judged by. For a separate preview it matches the exact build's
    /// box because the generator guarantees that ([`crate::Build::preview`]); the tests allow
    /// 0.001 mm.
    pub bounds: Option<Bounds>,
    pub values: Value,
}
