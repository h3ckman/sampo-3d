// SPDX-License-Identifier: MPL-2.0
// The G-code layer (WGSL, for Metal, Vulkan and WebGPU through wgpu). The frame block
// (frame.wgsl, group 0) comes first; the layer's own state is group 1.
//
// Beads: one instance per move, expanded in the vertex stage from the move's two points
// and its width and height into a 10-vertex prism with pointed ends: a diamond
// cross-section whose normals point away from the axis, so it shades round. Moves that
// shouldn't show (travel, hidden line types) collapse to a point outside the clip volume.
// Scrubbing changes only `gcode.first_move` and the instance count.

struct Segment {
    width: f32,
    height: f32,
    speed: f32,     // mm/s
    info: u32,      // kind (bits 0-7), feature-table index (8-15), tool (16-23), fan 0-255 (24-31)
}

// The light is the G-code preview's own (above and behind the viewer), not the frame's key light.
struct GCode {
    light: vec4<f32>,
    marker: vec4<f32>,      // xyz; w: size in mm
    first_move: u32,
    coloring: u32,          // 0 feature, 1 speed, 2 fan, 3 height, 4 width, 5 flow, 6 tool
    tool_count: u32,
    pad0: u32,
    range_min: f32,
    range_max: f32,
    pad1: f32,
    pad2: f32,
}

// Linear sRGB colours, laid out exactly as `VKRGCodePalette` in sampo3d_render.h.
struct Palette {
    features: array<vec4<f32>, 256>,
    gradient: array<vec4<f32>, 5>,
    tools: array<vec4<f32>, 16>,
    travel: vec4<f32>,
    marker: vec4<f32>,
    bed: vec4<f32>,
    background: vec4<f32>,
    visible: array<vec4<u32>, 16>,  // one byte per feature-table index
}

@group(1) @binding(0) var<uniform> gcode: GCode;
@group(1) @binding(1) var<uniform> palette: Palette;
// The move buffer's points, 12 bytes each (packed x, y, z): move m runs from point m to m + 1.
@group(1) @binding(2) var<storage, read> points: array<f32>;
@group(1) @binding(3) var<storage, read> segments: array<Segment>;

const KIND_TRAVEL: u32 = 0u;
const KIND_EXTRUSION: u32 = 1u;
const HIDDEN: vec4<f32> = vec4<f32>(0.0, 0.0, 2.0, 1.0);

struct ShadedOut {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) world: vec3<f32>,
    @location(2) color: vec3<f32>,
}

struct LineOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

fn point(i: u32) -> vec3<f32> {
    return vec3<f32>(points[3u * i], points[3u * i + 1u], points[3u * i + 2u]);
}

fn is_visible(feature: u32) -> bool {
    let word = palette.visible[feature / 16u][(feature / 4u) % 4u];
    return ((word >> ((feature % 4u) * 8u)) & 0xffu) != 0u;
}

fn gradient_color(t: f32) -> vec3<f32> {
    let x = clamp(t, 0.0, 1.0) * 4.0;
    let i = min(u32(x), 3u);
    return mix(palette.gradient[i].rgb, palette.gradient[i + 1u].rgb, x - f32(i));
}

fn segment_color(s: Segment) -> vec3<f32> {
    let feature = (s.info >> 8u) & 0xffu;
    let tool = (s.info >> 16u) & 0xffu;
    var value: f32;
    switch gcode.coloring {
        case 0u: { return palette.features[feature].rgb; }
        case 1u: { value = s.speed; }
        case 2u: { value = f32(s.info >> 24u) / 255.0; }
        case 3u: { value = s.height; }
        case 4u: { value = s.width; }
        case 5u: { value = max(0.0, (s.width - s.height) * s.height + 0.785398 * s.height * s.height) * s.speed; }
        default: { return palette.tools[min(tool, gcode.tool_count - 1u)].rgb; }
    }
    let span = gcode.range_max - gcode.range_min;
    var t = 0.5;
    if span > 1e-6 { t = (value - gcode.range_min) / span; }
    return gradient_color(t);
}

@vertex
fn bead_vertex(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> ShadedOut {
    var out: ShadedOut;
    let m = gcode.first_move + iid;
    let s = segments[m];
    let kind = s.info & 0xffu;
    let feature = (s.info >> 8u) & 0xffu;
    let p0 = point(m);
    let p1 = point(m + 1u);
    let d = p1 - p0;
    let len = length(d);
    if kind != KIND_EXTRUSION || !is_visible(feature) || len < 1e-5 {
        out.position = HIDDEN;
        out.normal = vec3<f32>(0.0);
        out.world = vec3<f32>(0.0);
        out.color = vec3<f32>(0.0);
        return out;
    }
    let dir = d / len;
    var side = cross(dir, vec3<f32>(0.0, 0.0, 1.0));
    let side_length = length(side);
    if side_length > 1e-4 { side = side / side_length; } else { side = vec3<f32>(1.0, 0.0, 0.0); }
    let up = cross(side, dir);
    let hw = max(s.width, 0.05) * 0.5;
    let hh = max(s.height, 0.05) * 0.5;
    var position: vec3<f32>;
    var normal: vec3<f32>;
    if vid >= 8u {
        let at_end = vid == 9u;
        normal = select(-dir, dir, at_end);
        position = select(p0, p1, at_end) - vec3<f32>(0.0, 0.0, hh) + normal * hw;
    } else {
        let at_end = vid >= 4u;
        let corner = vid & 3u;
        let center = select(p0, p1, at_end) - vec3<f32>(0.0, 0.0, hh);
        switch corner {
            case 0u: { normal = up; }
            case 1u: { normal = side; }
            case 2u: { normal = -up; }
            default: { normal = -side; }
        }
        position = center + normal * select(hw, hh, corner % 2u == 0u);
    }
    out.position = frame.view_projection * vec4<f32>(position, 1.0);
    out.normal = normal;
    out.world = position;
    out.color = segment_color(s);
    return out;
}

@vertex
fn marker_vertex(@location(0) local: vec3<f32>, @location(1) normal: vec3<f32>) -> ShadedOut {
    var out: ShadedOut;
    let position = gcode.marker.xyz + local * gcode.marker.w;
    out.position = frame.view_projection * vec4<f32>(position, 1.0);
    out.normal = normal;
    out.world = position;
    out.color = palette.marker.rgb;
    return out;
}

@fragment
fn shaded_fragment(in: ShadedOut) -> @location(0) vec4<f32> {
    var n = normalize(in.normal);
    let v = normalize(frame.eye.xyz - in.world);
    if dot(n, v) < 0.0 { n = -n; }
    let l = normalize(gcode.light.xyz);
    let key = max(dot(n, l), 0.0);
    let head = max(dot(n, v), 0.0);
    let h = normalize(l + v);
    let specular = pow(max(dot(n, h), 0.0), 32.0) * 0.12;
    return vec4<f32>(in.color * (0.28 + 0.42 * key + 0.34 * head) + specular, 1.0);
}

@vertex
fn travel_vertex(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> LineOut {
    var out: LineOut;
    let m = gcode.first_move + iid;
    if (segments[m].info & 0xffu) != KIND_TRAVEL {
        out.position = HIDDEN;
        out.color = vec4<f32>(0.0);
        return out;
    }
    out.position = frame.view_projection * vec4<f32>(point(m + vid), 1.0);
    out.color = palette.travel;
    return out;
}

@vertex
fn grid_vertex(@location(0) position: vec3<f32>) -> LineOut {
    var out: LineOut;
    out.position = frame.view_projection * vec4<f32>(position, 1.0);
    out.color = palette.bed;
    return out;
}

@fragment
fn line_fragment(in: LineOut) -> @location(0) vec4<f32> {
    return in.color;
}
