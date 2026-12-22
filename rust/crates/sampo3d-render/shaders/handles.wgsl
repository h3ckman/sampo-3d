// SPDX-License-Identifier: MPL-2.0
// Handles: flat colours, a little darker where they turn away from the viewer, in front of
// the scene.

// The front thousandth of the depth range: in front of the scene, still depth-tested among
// the handles themselves.
const HANDLE_DEPTH: f32 = 0.001;

@vertex
fn handle_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>) -> MeshOut {
    let world = object.model * vec4<f32>(position, 1.0);
    var out = MeshOut(frame.view_projection * world, world.xyz, (object.normal * vec4<f32>(normal, 0.0)).xyz);
    out.clip.z = clamp(out.clip.z, 0.0, out.clip.w) * HANDLE_DEPTH;
    return out;
}

@fragment
fn handle_fragment(in: MeshOut) -> @location(0) vec4<f32> {
    let view = normalize(frame.eye.xyz - in.world);
    let facing = abs(dot(normalize(in.normal), view));
    return vec4<f32>(object.color.rgb * (0.7 + 0.3 * facing), 1.0);
}
