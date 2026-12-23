// SPDX-License-Identifier: MPL-2.0
//! Binary size: one of three tiny libraries built for iOS and stripped by
//! `scripts/simplifier-size.sh`; the differences between them are each simplifier's cost.

use sampo3d_mesh::Mesh;

/// Builds a mesh from the caller's arrays and returns a triangle count, so the linker keeps
/// what this library is measuring.
///
/// # Safety
/// `positions` holds `vertices` × 3 floats and `indices` holds `count` indices.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sampo3d_size_probe(
    positions: *const [f32; 3],
    vertices: usize,
    indices: *const u32,
    count: usize,
    target: usize,
) -> usize {
    // SAFETY: the caller passes arrays of these lengths.
    let (positions, indices) = unsafe {
        (
            std::slice::from_raw_parts(positions, vertices),
            std::slice::from_raw_parts(indices, count),
        )
    };
    let Ok(mesh) = Mesh::from_flat(positions.to_vec(), indices) else {
        return 0;
    };
    simplify(&mesh, target)
}

fn simplify(mesh: &Mesh, target: usize) -> usize {
    use meshoptimizer_rs::{
        Limits, Positions, SimplifyOptions, SimplifySettings, Workspace, simplify,
    };
    let settings = SimplifySettings {
        target_index_count: target * 3,
        target_error: 1.0,
        options: SimplifyOptions::EMPTY,
    };
    let mut workspace = Workspace::new(Limits::default());
    let indices = mesh.flat_indices();
    match simplify(
        &indices,
        Positions::from_packed(&mesh.positions),
        settings,
        &mut workspace,
    ) {
        Ok(out) => Mesh::from_flat(mesh.positions.clone(), &out.indices)
            .map(|m| m.compacted().triangle_count())
            .unwrap_or(0),
        Err(_) => 0,
    }
}
