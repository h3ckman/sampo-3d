// SPDX-License-Identifier: MPL-2.0
// The frame, group 0 of every layer's shaders. Positions are millimetres with Z up.
struct Frame {
    view_projection: mat4x4<f32>,
    view: mat4x4<f32>,
    eye: vec4<f32>,
    // Towards the key light, in the world.
    light: vec4<f32>,
    // Width and height in pixels, and their reciprocals.
    viewport: vec4<f32>,
    // The build volume; w > 0 when one is set.
    volume_min: vec4<f32>,
    volume_max: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
