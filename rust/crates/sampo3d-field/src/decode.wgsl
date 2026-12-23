// SPDX-License-Identifier: MPL-2.0
// The triplane decoder over one slab of a density grid: one invocation per grid point, the same
// arithmetic as the CPU reference (decoder.rs, triplane.rs). gpu.rs fills in the markers (names
// between double underscores): whether f16 is enabled, the storage type for weights and hidden
// values (f32 or f16; sums are always f32), the reduction, the first layer's inputs in fours,
// and the layers, written out for this decoder's sizes so every loop has a constant bound and
// the hidden values can stay in registers. Weights are rows of vec4s, padded with zeros to
// whole fours. The triplane is the host's numbers as they came, f32 or f16 (the latter widened,
// exactly, as it's read).
__ENABLE_F16__

alias S = __SCALAR__;
// Whether the planes' samples are averaged (true) or concatenated, and room for the averages.
const MEAN: bool = __MEAN__;
const SUMS: u32 = __SUMS__;

struct Params {
    resolution: u32,
    // The slab's first x-layer, and its points (x-layers · resolution²).
    first_layer: u32,
    points: u32,
    channels: u32,
    rows: u32,
    columns: u32,
    pad0: u32,
    pad2: u32,
    // Each plane's (columns axis, rows axis), as model axis indices.
    plane_axes: vec4<u32>,
    plane2_axes: vec4<u32>,
    radius: f32,
    density_bias: f32,
    // 0 none, 1 exp, 2 softplus, 3 relu.
    density_activation: u32,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> triplane: array<__TRIPLANE__>;
@group(0) @binding(2) var<storage, read> weights: array<vec4<S>>;
@group(0) @binding(3) var<storage, read_write> density: array<f32>;

// torch.linspace(0, 1, n)[i], scaled to the radius and back to −1..1 (decoder.rs, grid_point).
fn grid_point(i: u32) -> f32 {
    let n = params.resolution;
    let step = 1.0 / f32(n - 1u);
    var t: f32;
    if (i < n / 2u) {
        t = f32(i) * step;
    } else {
        t = 1.0 - f32(n - 1u - i) * step;
    }
    let r = params.radius;
    let p = (t - 0.0) / (1.0 - 0.0) * (r - (-r)) + (-r);
    return (p - (-r)) / (r - (-r)) * 2.0 + (-1.0);
}

fn silu(x: vec4<f32>) -> vec4<f32> {
    return x / (1.0 + exp(-x));
}

fn relu(x: vec4<f32>) -> vec4<f32> {
    return max(x, vec4<f32>(0.0));
}

// Four outputs of one layer: row r of the weights starts at vec4 `row + r · inputs4`.
fn dot4(row: u32, inputs4: u32, q: u32, x: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(
        dot(vec4<f32>(weights[row + q]), x),
        dot(vec4<f32>(weights[row + inputs4 + q]), x),
        dot(vec4<f32>(weights[row + 2u * inputs4 + q]), x),
        dot(vec4<f32>(weights[row + 3u * inputs4 + q]), x),
    );
}

fn density_activate(x: f32) -> f32 {
    let code = params.density_activation;
    if (code == 1u) {
        return exp(x);
    }
    if (code == 2u) {
        if (x > 20.0) {
            return x;
        }
        return log(1.0 + exp(x));
    }
    if (code == 3u) {
        return max(x, 0.0);
    }
    return x;
}

fn texel(plane: u32, channel: u32, x: f32, y: f32) -> f32 {
    if (x < 0.0 || y < 0.0 || x >= f32(params.columns) || y >= f32(params.rows)) {
        return 0.0;
    }
    let w = params.columns;
    let h = params.rows;
    return f32(triplane[((plane * params.channels + channel) * h + u32(y)) * w + u32(x)]);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {
    let index = id.x + id.y * groups.x * 64u;
    if (index >= params.points) {
        return;
    }
    let n = params.resolution;
    let g = vec3<f32>(
        grid_point(params.first_layer + index / (n * n)),
        grid_point(index / n % n),
        grid_point(index % n),
    );
    // The first layer's inputs, zero past the features.
    var h0: array<vec4<S>, __FEATURES4__>;
    let c = params.channels;
    var sums: array<f32, SUMS>;
    for (var p = 0u; p < 3u; p++) {
        var axes: vec2<u32>;
        if (p == 0u) {
            axes = params.plane_axes.xy;
        } else if (p == 1u) {
            axes = params.plane_axes.zw;
        } else {
            axes = params.plane2_axes.xy;
        }
        let ix = ((g[axes.x] + 1.0) * f32(params.columns) - 1.0) / 2.0;
        let iy = ((g[axes.y] + 1.0) * f32(params.rows) - 1.0) / 2.0;
        let ix_nw = floor(ix);
        let iy_nw = floor(iy);
        let ix_se = ix_nw + 1.0;
        let iy_se = iy_nw + 1.0;
        let nw = (ix_se - ix) * (iy_se - iy);
        let ne = (ix - ix_nw) * (iy_se - iy);
        let sw = (ix_se - ix) * (iy - iy_nw);
        let se = (ix - ix_nw) * (iy - iy_nw);
        for (var ch = 0u; ch < c; ch++) {
            var v = 0.0;
            v += texel(p, ch, ix_nw, iy_nw) * nw;
            v += texel(p, ch, ix_se, iy_nw) * ne;
            v += texel(p, ch, ix_nw, iy_se) * sw;
            v += texel(p, ch, ix_se, iy_se) * se;
            if (MEAN) {
                // (s0 + s1 + s2) / 3, summed in f32 as the CPU does.
                if (p == 0u) {
                    sums[ch] = v;
                } else if (p == 1u) {
                    sums[ch] += v;
                } else {
                    h0[ch / 4u][ch % 4u] = S((sums[ch] + v) / 3.0);
                }
            } else {
                let i = p * c + ch;
                h0[i / 4u][i % 4u] = S(v);
            }
        }
    }
    var raw = 0.0;
__NETWORK__
    density[index] = density_activate(raw + params.density_bias);
}
