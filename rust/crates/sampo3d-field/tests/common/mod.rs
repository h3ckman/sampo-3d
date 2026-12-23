// SPDX-License-Identifier: MPL-2.0
//! Test inputs: safetensors files written by hand, a triplane that encodes a sphere, and
//! TripoSR-shaped decoders with random weights.
#![allow(dead_code)]

use sampo3d_field::{
    Activation, Decoder, DensityActivation, FeatureReduction, Layer, Meshing, PlaneAxes, Triplane,
};

/// A safetensors file of `tensors` (name, shape, values), stored as F32 or, with `half`, F16.
pub fn safetensors(tensors: &[(&str, Vec<usize>, Vec<f32>)], half: bool) -> Vec<u8> {
    let mut header = serde_json::Map::new();
    let mut data = Vec::new();
    for (name, shape, values) in tensors {
        let start = data.len();
        for &v in values {
            if half {
                data.extend_from_slice(&to_half(v).to_le_bytes());
            } else {
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        header.insert(
            (*name).to_owned(),
            serde_json::json!({
                "dtype": if half { "F16" } else { "F32" },
                "shape": shape,
                "data_offsets": [start, data.len()],
            }),
        );
    }
    header.insert("__metadata__".into(), serde_json::json!({ "format": "pt" }));
    let mut json = serde_json::to_vec(&header).unwrap();
    while !json.len().is_multiple_of(8) {
        json.push(b' ');
    }
    let mut file = (json.len() as u64).to_le_bytes().to_vec();
    file.extend(json);
    file.extend(data);
    file
}

/// The nearest half, for tests (values here are well within range).
fn to_half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let e = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if v == 0.0 || e <= 0 {
        return sign;
    }
    let m = bits & 0x7f_ffff;
    let mut h = ((e as u32) << 10) | (m >> 13);
    if m & 0x1fff > 0x1000 || (m & 0x1fff == 0x1000 && h & 1 == 1) {
        h += 1;
    }
    sign | h as u16
}

/// A deterministic random source.
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Noise {
        Noise(seed)
    }

    /// Uniform in −1..1.
    pub fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

/// A `channels`-channel triplane of `size`² texels, all random.
pub fn random_triplane(noise: &mut Noise, channels: usize, size: usize, scale: f32) -> Triplane {
    let values = (0..3 * channels * size * size)
        .map(|_| noise.next() * scale)
        .collect();
    Triplane::new(channels, size, size, values, PlaneAxes::TRIPOSR, 0.87).unwrap()
}

/// A decoder of TripoSR's shape (`inputs` → `hidden` × `depth` → 4), its weights random with
/// Kaiming-uniform's spread, and a bias on the density so some of the grid is inside.
pub fn random_decoder(noise: &mut Noise, inputs: usize, hidden: usize, depth: usize) -> Decoder {
    let mut layers = Vec::new();
    let mut width = inputs;
    for n in 0..=depth {
        let outputs = if n == depth { 4 } else { hidden };
        let bound = (6.0 / width as f32).sqrt();
        layers.push(Layer {
            inputs: width,
            outputs,
            weight: (0..outputs * width).map(|_| noise.next() * bound).collect(),
            bias: Some((0..outputs).map(|_| noise.next() * 0.1).collect()),
            activation: if n == depth {
                Activation::None
            } else {
                Activation::Silu
            },
        });
        width = outputs;
    }
    Decoder {
        reduction: FeatureReduction::Concat,
        layers,
        density_output: 0,
        color_outputs: [1, 2, 3],
        density_bias: -1.0,
        density_activation: DensityActivation::Exp,
        color_sigmoid: true,
        radius: 0.87,
        meshing: Meshing {
            iso_level: Some(1.0),
            resolution: Some(32),
        },
    }
}

/// A triplane and decoder whose density is r² − (x² + y² + z²): plane (x, y) holds x² + y²,
/// plane (x, z) holds z², plane (y, z) nothing, and one linear layer adds them up.
pub fn sphere(radius: f32, size: usize) -> (Triplane, Decoder) {
    let extent = 0.87f32;
    // Texel centers with align_corners false.
    let at = |i: usize| ((i as f32 + 0.5) / size as f32 * 2.0 - 1.0) * extent;
    let mut values = vec![0.0f32; 3 * size * size];
    for row in 0..size {
        for column in 0..size {
            let (u, v) = (at(column), at(row));
            values[row * size + column] = u * u + v * v;
            values[size * size + row * size + column] = v * v;
        }
    }
    let triplane = Triplane::new(1, size, size, values, PlaneAxes::TRIPOSR, extent).unwrap();
    let decoder = Decoder {
        reduction: FeatureReduction::Concat,
        layers: vec![Layer {
            inputs: 3,
            outputs: 4,
            weight: vec![-1.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            bias: Some(vec![radius * radius, 0.0, 0.0, 0.0]),
            activation: Activation::None,
        }],
        density_output: 0,
        color_outputs: [1, 2, 3],
        density_bias: 0.0,
        density_activation: DensityActivation::None,
        color_sigmoid: true,
        radius: extent,
        meshing: Meshing {
            iso_level: Some(0.0),
            resolution: Some(48),
        },
    };
    (triplane, decoder)
}
