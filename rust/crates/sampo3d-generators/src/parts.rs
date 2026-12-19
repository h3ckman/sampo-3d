// SPDX-License-Identifier: MPL-2.0
//! What a build makes: named meshes and their measures.

use sampo3d_mesh::{Mesh, Stats};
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
