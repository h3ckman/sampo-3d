// SPDX-License-Identifier: MPL-2.0
// Objects placed in the world, group 1 with a dynamic offset per object.
struct Object {
    model: mat4x4<f32>,
    // The inverse transpose of the model matrix, for normals.
    normal: mat4x4<f32>,
    color: vec4<f32>,
    // 1 selected, 2 hovered.
    flags: u32,
    // What picking reports.
    id: u32,
    pad0: u32,
    pad1: u32,
}

@group(1) @binding(0) var<uniform> object: Object;

struct MeshOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
}

@vertex
fn flat_vertex(@location(0) position: vec3<f32>) -> MeshOut {
    let world = object.model * vec4<f32>(position, 1.0);
    return MeshOut(frame.view_projection * world, world.xyz, vec3<f32>(0.0, 0.0, 1.0));
}

@vertex
fn smooth_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>) -> MeshOut {
    let world = object.model * vec4<f32>(position, 1.0);
    return MeshOut(frame.view_projection * world, world.xyz, (object.normal * vec4<f32>(normal, 0.0)).xyz);
}
