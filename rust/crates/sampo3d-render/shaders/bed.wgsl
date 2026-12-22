// SPDX-License-Identifier: MPL-2.0
// The bed: the plate and its lines, coloured per vertex.

struct ColorOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn colored_vertex(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>) -> ColorOut {
    return ColorOut(frame.view_projection * vec4<f32>(position, 1.0), color);
}

@fragment
fn colored_fragment(in: ColorOut) -> @location(0) vec4<f32> {
    return in.color;
}
