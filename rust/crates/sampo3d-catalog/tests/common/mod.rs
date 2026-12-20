// SPDX-License-Identifier: MPL-2.0
//! Helpers for the catalog's tests.
#![allow(dead_code)]

use sampo3d_catalog::registry;
use sampo3d_generators::{BuildError, Built, Context, Mesh};
use serde_json::Value;

pub fn build(id: &str, values: Value) -> Result<Built, BuildError> {
    registry().build(id, &values, &Context::default())
}

/// The one mesh of a one-part build.
pub fn mesh(built: &Built) -> &Mesh {
    assert_eq!(built.parts.len(), 1);
    &built.parts.parts[0].mesh
}

/// The genus of a closed one-piece mesh: how many holes go through it.
pub fn genus(mesh: &Mesh) -> i64 {
    let v = mesh.positions.len() as i64;
    let f = mesh.triangle_count() as i64;
    let e = 3 * f / 2;
    (2 - (v - e + f)) / 2
}
