// SPDX-License-Identifier: MPL-2.0
//! The G-code layer's part of the C ABI: a document's move buffer (`docs/spec.md`, "The
//! G-code move buffer") becomes a layer of a scene, and each frame says which moves show and
//! how. `VKRGCodeSegment`, `VKRGCodePalette` and `VKRGCodeState` are laid out as GCodeKit
//! and the shader expect them.

use super::{guarded, invalid};
use crate::layers::GCodeLayer;
use crate::layers::gcode::{GCodeState, Palette, Segment, max_moves};
use crate::{Context, Scene};

/// `VKRGCodeState.coloring`: by line type, speed, fan, layer height, line width, volumetric
/// flow, tool.
pub const VKR_GCODE_COLORING_FEATURE: u32 = 0;
pub const VKR_GCODE_COLORING_SPEED: u32 = 1;
pub const VKR_GCODE_COLORING_FAN: u32 = 2;
pub const VKR_GCODE_COLORING_HEIGHT: u32 = 3;
pub const VKR_GCODE_COLORING_WIDTH: u32 = 4;
pub const VKR_GCODE_COLORING_FLOW: u32 = 5;
pub const VKR_GCODE_COLORING_TOOL: u32 = 6;

/// Move kinds in `VKRGCodeSegment.info` bits 0-7; every other kind draws nothing.
pub const VKR_GCODE_KIND_TRAVEL: u32 = 0;
pub const VKR_GCODE_KIND_EXTRUSION: u32 = 1;

/// The most moves one G-code layer can hold on this device.
///
/// # Safety
/// `context` is valid or null (0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_gcode_max_moves(context: *const Context) -> u64 {
    unsafe { context.as_ref() }.map_or(0, max_moves)
}

/// Adds a G-code layer and returns its id in `out_layer`. `points` holds `move_count + 1`
/// packed points (x, y, z floats): move m runs from point m to m + 1. `grid` holds
/// `grid_vertex_count` packed points forming a line list for a bed grid, or is null. Both are
/// read in place and copied once, into GPU memory. The layer draws nothing until
/// `vkr_gcode_layer_set` gives it a range.
///
/// # Safety
/// The arrays hold what the counts say; `out_layer` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_add_gcode_layer(
    context: *const Context,
    scene: *mut Scene,
    points: *const f32,
    segments: *const Segment,
    move_count: usize,
    grid: *const f32,
    grid_vertex_count: usize,
    out_layer: *mut u32,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        if out_layer.is_null() || points.is_null() || segments.is_null() {
            return Err(invalid("points, segments and out_layer are required"));
        }
        if move_count as u64 > crate::layers::gcode::bounds::MAX_MOVES {
            return Err(crate::Error::OutOfMemory(format!("{move_count} moves")));
        }
        let points = unsafe { std::slice::from_raw_parts(points, (move_count + 1) * 3) };
        let segments = unsafe { std::slice::from_raw_parts(segments, move_count) };
        let grid = if grid.is_null() || grid_vertex_count == 0 {
            &[][..]
        } else {
            let floats = grid_vertex_count
                .checked_mul(3)
                .ok_or_else(|| invalid("grid_vertex_count"))?;
            unsafe { std::slice::from_raw_parts(grid, floats) }
        };
        let layer = GCodeLayer::new(context, points, segments, grid)?;
        let id = scene.add_layer(Box::new(layer));
        unsafe { *out_layer = id };
        Ok(())
    })
}

/// Which moves of a G-code layer show, and how. A range past the last move is refused
/// (`VKR_ERR_INVALID_ARGUMENT`) and leaves the layer as it was.
///
/// # Safety
/// Every pointer is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_gcode_layer_set(
    scene: *mut Scene,
    layer: u32,
    state: *const GCodeState,
    palette: *const Palette,
) -> i32 {
    guarded(|| {
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let state = unsafe { state.as_ref() }.ok_or_else(|| invalid("no state"))?;
        let palette = unsafe { palette.as_ref() }.ok_or_else(|| invalid("no palette"))?;
        scene
            .layer_mut::<GCodeLayer>(layer)
            .ok_or_else(|| invalid("no G-code layer with that id"))?
            .set(state, palette)
    })
}

/// Default colours (white beads, blue travel), every line type visible.
///
/// # Safety
/// `palette` is valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_gcode_palette_init(palette: *mut Palette) {
    if let Some(palette) = unsafe { palette.as_mut() } {
        *palette = Palette::default();
    }
}

/// No moves shown, coloured by line type, one tool, no marker, no travel.
///
/// # Safety
/// `state` is valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_gcode_state_init(state: *mut GCodeState) {
    if let Some(state) = unsafe { state.as_mut() } {
        *state = GCodeState::default();
    }
}
