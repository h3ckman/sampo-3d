// SPDX-License-Identifier: MPL-2.0
//! The G-code shader's reads stay inside their buffers for any input.
//!
//! Move buffers come from G-code files, which come from anywhere, so their contents are
//! untrusted. The shader never uses that content as an index without masking or capping
//! it; the only indices that grow with the input are the move range and the instance and
//! vertex numbers, which the CPU checks before every draw. [`ShaderReads`] repeats the
//! shader's index arithmetic in `u32` (wrapping, as WGSL's does) so tests and the fuzz
//! target (`rust/fuzz`, `gcode_bounds`) can show that every read stays inside its buffer for any input that
//! passes [`check_scene`] and [`check_draw`]. wgpu's own bounds checks stay on as well; these
//! checks are what would let them go, and what keeps an out-of-range draw an error rather
//! than a clamped read.

use crate::Error;

/// The most moves any scene may hold, whatever the device allows: the shader reads float
/// `3 * (m + 1) + 2` of the points, which must not wrap in `u32`.
pub const MAX_MOVES: u64 = (u32::MAX as u64 - 2) / 3 - 1;

/// Floats per point and points per move, as the shader indexes them.
const FLOATS_PER_POINT: u64 = 3;

/// A scene of `move_count` moves may be uploaded.
pub fn check_scene(move_count: u64, device_max: u64) -> Result<(), Error> {
    if move_count == 0 {
        return Err(Error::InvalidArgument(
            "a scene needs at least one move".into(),
        ));
    }
    let max = device_max.min(MAX_MOVES);
    if move_count > max {
        return Err(Error::OutOfMemory(format!(
            "{move_count} moves; at most {max} on this device"
        )));
    }
    Ok(())
}

/// Moves `first_move ..< first_move + move_count` may be drawn from a scene of
/// `scene_moves` moves (computed without wrapping).
pub fn check_draw(scene_moves: u32, first_move: u32, move_count: u32) -> Result<(), Error> {
    let end = u64::from(first_move) + u64::from(move_count);
    if end > u64::from(scene_moves) {
        return Err(Error::InvalidArgument(format!(
            "moves {first_move}..{end} of {scene_moves}"
        )));
    }
    Ok(())
}

/// The indices one vertex invocation reads, computed as `gcode.wgsl` computes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShaderReads {
    /// Into `segments`.
    pub segment: u32,
    /// The highest float read from `points` (bead: `point(m + 1)`; travel: `point(m + vid)`).
    pub point_float: u32,
    /// Into `palette.features` and the `palette.visible` bytes.
    pub feature: u32,
    /// Into `palette.visible`: the vec4 and its lane.
    pub visible_vec: u32,
    pub visible_lane: u32,
    /// Into `palette.tools`.
    pub tool: u32,
    /// Into `palette.gradient`: the lower stop (the upper is one more).
    pub gradient: u32,
}

impl ShaderReads {
    /// For instance `instance` of a draw starting at `first_move`, a segment with `info`,
    /// `tool_count` as uploaded (after [`uploaded_tool_count`]) and the gradient position
    /// `t` (any float, NaN included: the shader's `u32(x)` of NaN is unspecified, so every
    /// value is tried by the caller through `gradient_raw`).
    pub fn new(
        first_move: u32,
        instance: u32,
        info: u32,
        tool_count: u32,
        gradient_raw: u32,
    ) -> ShaderReads {
        let m = first_move.wrapping_add(instance);
        let feature = (info >> 8) & 0xff;
        let tool = (info >> 16) & 0xff;
        let last_point = m.wrapping_add(1);
        ShaderReads {
            segment: m,
            point_float: 3u32.wrapping_mul(last_point).wrapping_add(2),
            feature,
            visible_vec: feature / 16,
            visible_lane: (feature / 4) % 4,
            tool: tool.min(tool_count.wrapping_sub(1)),
            gradient: gradient_raw.min(3),
        }
    }

    /// Every read is inside its buffer for a scene of `scene_moves` moves.
    pub fn in_bounds(&self, scene_moves: u32) -> bool {
        u64::from(self.segment) < u64::from(scene_moves)
            && u64::from(self.point_float) < (u64::from(scene_moves) + 1) * FLOATS_PER_POINT
            && self.feature < 256
            && self.visible_vec < 16
            && self.visible_lane < 4
            && self.tool < 16
            && self.gradient + 1 < 5
    }
}

/// `tool_count` as the layer uploads it.
pub fn uploaded_tool_count(tool_count: u32) -> u32 {
    tool_count.clamp(1, 16)
}

/// Checks one draw the way the renderer does and, if it's accepted, that every instance's
/// reads are in bounds. Returns whether the draw was accepted. Panics on an out-of-bounds
/// read: the property the tests and the fuzz target assert.
pub fn assert_draw_safe(
    scene_moves: u32,
    first_move: u32,
    move_count: u32,
    info: u32,
    tool_count: u32,
    gradient_raw: u32,
) -> bool {
    if check_scene(u64::from(scene_moves), MAX_MOVES).is_err()
        || check_draw(scene_moves, first_move, move_count).is_err()
    {
        return false;
    }
    let tools = uploaded_tool_count(tool_count);
    // The first and last instance bound every one between (the arithmetic is monotonic
    // without wrapping, and the checks above rule wrapping out).
    for instance in [0, move_count.saturating_sub(1)] {
        if move_count == 0 {
            break;
        }
        let reads = ShaderReads::new(first_move, instance, info, tools, gradient_raw);
        assert!(
            reads.in_bounds(scene_moves),
            "out of bounds: {reads:?} for {scene_moves} moves, draw {first_move}+{move_count}"
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_scene_cannot_wrap_point_indices() {
        let moves = MAX_MOVES as u32;
        let reads = ShaderReads::new(0, moves - 1, u32::MAX, 16, u32::MAX);
        assert!(reads.in_bounds(moves));
        assert!(
            check_scene(MAX_MOVES + 1, u64::MAX).is_err(),
            "one more would wrap 3 * (m + 1) + 2"
        );
        assert!(3 * (MAX_MOVES + 1) + 2 <= u64::from(u32::MAX));
    }

    #[test]
    fn hostile_segment_contents_stay_in_bounds() {
        // Every feature and tool byte, any fan, the extreme tool counts, any gradient value.
        for info in [0, u32::MAX, 0x00ff_ff01, 0xff00_0000, 0x0012_3401] {
            for tool_count in [0, 1, 16, 17, u32::MAX] {
                for gradient in [0, 3, 4, u32::MAX] {
                    assert!(assert_draw_safe(10, 0, 10, info, tool_count, gradient));
                }
            }
        }
    }

    #[test]
    fn draws_past_the_end_or_wrapping_are_refused() {
        assert!(!assert_draw_safe(10, 5, 6, 0, 1, 0));
        assert!(
            !assert_draw_safe(10, u32::MAX, 2, 0, 1, 0),
            "first_move + count wraps in u32"
        );
        assert!(
            !assert_draw_safe(0, 0, 0, 0, 1, 0),
            "empty scenes are refused at upload"
        );
        assert!(
            assert_draw_safe(10, 10, 0, 0, 1, 0),
            "an empty range draws nothing"
        );
        assert!(assert_draw_safe(10, 9, 1, 0, 1, 0));
    }

    #[test]
    fn a_small_exhaustive_sweep() {
        for scene in 1..12u32 {
            for first in 0..14u32 {
                for count in 0..14u32 {
                    let accepted = assert_draw_safe(scene, first, count, 0xffff_ffff, 3, 7);
                    assert_eq!(accepted, first + count <= scene);
                }
            }
        }
    }
}
