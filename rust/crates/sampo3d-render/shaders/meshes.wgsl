// SPDX-License-Identifier: MPL-2.0
// Meshes on a plate: simple lighting, selection and hover, and a striped tint outside the
// build volume. Colours are linear; targets are sRGB, so the hardware encodes them.

fn shade(world: vec3<f32>, surface_normal: vec3<f32>) -> vec4<f32> {
    let view = normalize(frame.eye.xyz - world);
    // Both sides are lit as if they faced the viewer: meshes from files are often open or
    // wound inconsistently.
    var n = surface_normal;
    if dot(n, view) < 0.0 {
        n = -n;
    }
    var base = object.color.rgb;
    let selected = (object.flags & 1u) != 0u;
    if selected {
        base = base * 0.6 + vec3<f32>(0.0, 0.35, 0.9) * 0.4;
    }
    if (object.flags & 2u) != 0u {
        base = base * 0.85 + vec3<f32>(0.15);
    }
    let light = frame.light.xyz;
    let diffuse = max(dot(n, light), 0.0);
    // Sky above, ground below: surfaces facing away from the light still read.
    let ambient = mix(0.22, 0.42, n.z * 0.5 + 0.5);
    let half_vector = normalize(light + view);
    let specular = pow(max(dot(n, half_vector), 0.0), 48.0) * 0.2;
    var color = base * (ambient + 0.68 * diffuse) + vec3<f32>(specular);
    if selected {
        let rim = pow(1.0 - max(dot(n, view), 0.0), 3.0);
        color += vec3<f32>(0.1, 0.45, 1.0) * rim * 0.5;
    }
    if frame.volume_min.w > 0.0 {
        let below = world < frame.volume_min.xyz - vec3<f32>(0.01);
        let above = world > frame.volume_max.xyz + vec3<f32>(0.01);
        if any(below) || any(above) {
            // Diagonal stripes, so the warning doesn't rely on colour alone.
            let stripe = fract((world.x + world.y + world.z) * 0.125) < 0.5;
            color = mix(color, select(vec3<f32>(0.75, 0.05, 0.05), vec3<f32>(1.0, 0.3, 0.25), stripe), 0.65);
        }
    }
    return vec4<f32>(color, 1.0);
}

@fragment
fn flat_fragment(in: MeshOut) -> @location(0) vec4<f32> {
    // The triangle's own normal from screen-space derivatives: flat shading without
    // splitting vertices.
    return shade(in.world, normalize(cross(dpdx(in.world), dpdy(in.world))));
}

@fragment
fn smooth_fragment(in: MeshOut) -> @location(0) vec4<f32> {
    return shade(in.world, normalize(in.normal));
}

struct PickOut {
    @location(0) id: u32,
    @location(1) point: vec4<f32>,
}

@fragment
fn pick_fragment(in: MeshOut) -> PickOut {
    return PickOut(object.id, vec4<f32>(in.world, 1.0));
}
