// SPDX-License-Identifier: MPL-2.0
//! No G-code layer and draw range the renderer accepts make the shader read outside a buffer, whatever the
//! move buffer holds (`sampo3d_render::layers::gcode::bounds`).
#![no_main]
use libfuzzer_sys::fuzz_target;
use sampo3d_render::layers::gcode::bounds::{
    MAX_MOVES, ShaderReads, assert_draw_safe, check_draw, check_scene, uploaded_tool_count,
};

fuzz_target!(|data: &[u8]| {
    let mut words = data
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    let mut next = || words.next().unwrap_or(0);
    let (scene_moves, first, count, info, tools, gradient, pick) =
        (next(), next(), next(), next(), next(), next(), next());
    if !assert_draw_safe(scene_moves, first, count, info, tools, gradient) || count == 0 {
        return;
    }
    // Any instance in between, not only the ends.
    assert!(
        check_scene(u64::from(scene_moves), MAX_MOVES).is_ok()
            && check_draw(scene_moves, first, count).is_ok()
    );
    let reads = ShaderReads::new(
        first,
        pick % count,
        info,
        uploaded_tool_count(tools),
        gradient,
    );
    assert!(reads.in_bounds(scene_moves), "{reads:?}");
});
