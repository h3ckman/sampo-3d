// SPDX-License-Identifier: MPL-2.0
//! The decoder: TripoSR's NeRFMLP with its renderer's settings (tsr/models/network_utils.py,
//! tsr/models/nerf_renderer.py), and [`decode`], the CPU reference that evaluates it over a
//! grid the way `TSR.extract_mesh` does (tsr/system.py, tsr/models/isosurface.py).

use std::path::Path;

use crate::format::{self, DecoderManifest, TRIPLANE_DECODER_FORMAT};
use crate::safetensors::SafeTensors;
use crate::{FieldError, FieldGrid, Inside, TriplaneView};

/// A hidden layer's activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Activation {
    /// x · sigmoid(x) (TripoSR).
    Silu,
    /// max(x, 0).
    Relu,
    /// x.
    None,
}

impl Activation {
    fn parse(name: &str) -> Result<Activation, FieldError> {
        match name {
            "silu" => Ok(Activation::Silu),
            "relu" => Ok(Activation::Relu),
            "none" => Ok(Activation::None),
            other => Err(FieldError::Manifest(format!(
                "activation {other}; silu, relu or none"
            ))),
        }
    }

    fn apply(self, x: f32) -> f32 {
        match self {
            Activation::Silu => x / (1.0 + (-x).exp()),
            Activation::Relu => x.max(0.0),
            Activation::None => x,
        }
    }
}

/// What turns the density output (plus its bias) into a density.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DensityActivation {
    /// eˣ (TripoSR's config.yaml).
    Exp,
    /// eˣ going forward; only the gradient is truncated (the code's default).
    TruncExp,
    /// ln(1 + eˣ), PyTorch's (x above 20 passes through).
    Softplus,
    /// max(x, 0).
    Relu,
    /// x.
    None,
}

impl DensityActivation {
    fn parse(name: &str) -> Result<DensityActivation, FieldError> {
        match name {
            "exp" => Ok(DensityActivation::Exp),
            "truncExp" => Ok(DensityActivation::TruncExp),
            "softplus" => Ok(DensityActivation::Softplus),
            "relu" => Ok(DensityActivation::Relu),
            "none" => Ok(DensityActivation::None),
            other => Err(FieldError::Manifest(format!(
                "densityActivation {other}; exp, truncExp, softplus, relu or none"
            ))),
        }
    }

    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub(crate) fn code(self) -> u32 {
        match self {
            DensityActivation::None => 0,
            DensityActivation::Exp | DensityActivation::TruncExp => 1,
            DensityActivation::Softplus => 2,
            DensityActivation::Relu => 3,
        }
    }

    fn apply(self, x: f32) -> f32 {
        match self {
            DensityActivation::Exp | DensityActivation::TruncExp => x.exp(),
            DensityActivation::Softplus if x > 20.0 => x,
            DensityActivation::Softplus => x.exp().ln_1p(),
            DensityActivation::Relu => x.max(0.0),
            DensityActivation::None => x,
        }
    }
}

/// How the three planes' samples become the first layer's input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FeatureReduction {
    /// Plane 0's channels, then plane 1's, then plane 2's (TripoSR).
    Concat,
    /// Their mean, channel by channel.
    Mean,
}

/// One fully connected layer: `activation(weight · input + bias)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Inputs.
    pub inputs: usize,
    /// Outputs.
    pub outputs: usize,
    /// `[outputs, inputs]`, row-major, as `nn.Linear` stores it.
    pub weight: Vec<f32>,
    /// One per output, or none.
    pub bias: Option<Vec<f32>>,
    /// Applied to each output.
    pub activation: Activation,
}

/// The model's own meshing defaults, which a caller may override.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meshing {
    /// The density where the surface is (TripoSR: 25).
    pub iso_level: Option<f32>,
    /// Grid points per side (TripoSR: 256).
    pub resolution: Option<usize>,
}

/// What the decoder answers at a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// How solid the object is there, after the density activation.
    pub density: f32,
    /// Red, green and blue, after the color activation.
    pub color: [f32; 3],
}

/// A triplane decoder: everything decoding needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoder {
    /// How the planes' samples combine.
    pub reduction: FeatureReduction,
    /// The layers, in order.
    pub layers: Vec<Layer>,
    /// Which of the last layer's outputs is the density.
    pub density_output: usize,
    /// Which are red, green and blue.
    pub color_outputs: [usize; 3],
    /// Added to the density output before its activation (TripoSR: −1).
    pub density_bias: f32,
    /// The density's activation.
    pub density_activation: DensityActivation,
    /// Whether the color goes through a sigmoid (TripoSR) or not.
    pub color_sigmoid: bool,
    /// The half-size of the space the decoder was trained in; must equal the triplane's.
    pub radius: f32,
    /// The model's meshing defaults.
    pub meshing: Meshing,
}

impl Decoder {
    /// A decoder from its manifest (`spec/formats/triplane-decoder.schema.json`) and its
    /// sidecar's bytes.
    pub fn from_manifest(json: &str, sidecar: &[u8]) -> Result<Decoder, FieldError> {
        let manifest: DecoderManifest = format::parse(json, TRIPLANE_DECODER_FORMAT)?;
        let tensors = SafeTensors::parse(sidecar)?;
        let mut layers = Vec::with_capacity(manifest.layers.len());
        for (n, layer) in manifest.layers.iter().enumerate() {
            let weight = tensors.tensor(&layer.weight)?;
            if weight.shape != [layer.outputs, layer.inputs] {
                return Err(FieldError::Mismatch(format!(
                    "layer {n}'s weight {} is {:?}, the manifest says [{}, {}]",
                    layer.weight, weight.shape, layer.outputs, layer.inputs
                )));
            }
            let bias = match &layer.bias {
                Some(name) => {
                    let bias = tensors.tensor(name)?;
                    if bias.shape != [layer.outputs] {
                        return Err(FieldError::Mismatch(format!(
                            "layer {n}'s bias {name} is {:?}, the manifest says [{}]",
                            bias.shape, layer.outputs
                        )));
                    }
                    Some(bias.values)
                }
                None => None,
            };
            layers.push(Layer {
                inputs: layer.inputs,
                outputs: layer.outputs,
                weight: weight.values,
                bias,
                activation: Activation::parse(&layer.activation)?,
            });
        }
        let reduction = match manifest.feature_reduction.as_str() {
            "concat" => FeatureReduction::Concat,
            "mean" => FeatureReduction::Mean,
            other => {
                return Err(FieldError::Manifest(format!(
                    "featureReduction {other}; concat or mean"
                )));
            }
        };
        let color_sigmoid = match manifest.color_activation.as_str() {
            "sigmoid" => true,
            "none" => false,
            other => {
                return Err(FieldError::Manifest(format!(
                    "colorActivation {other}; sigmoid or none"
                )));
            }
        };
        let meshing = manifest.meshing.map_or(Meshing::default(), |m| Meshing {
            iso_level: m.iso_level,
            resolution: m.resolution,
        });
        let decoder = Decoder {
            reduction,
            layers,
            density_output: manifest.outputs.density,
            color_outputs: manifest.outputs.color,
            density_bias: manifest.density_bias,
            density_activation: DensityActivation::parse(&manifest.density_activation)?,
            color_sigmoid,
            radius: manifest.radius as f32,
            meshing,
        };
        decoder.check()?;
        Ok(decoder)
    }

    /// A decoder from its manifest file, with the sidecar it names beside it.
    pub fn load(manifest: &Path) -> Result<Decoder, FieldError> {
        let (json, sidecar) = format::read_manifest(manifest)?;
        Decoder::from_manifest(&json, &sidecar)
    }

    /// Checks that the layers chain and the outputs exist.
    pub fn check(&self) -> Result<(), FieldError> {
        let mismatch = |r: String| Err(FieldError::Mismatch(r));
        let Some(last) = self.layers.last() else {
            return mismatch("a decoder needs at least one layer".into());
        };
        for (n, layer) in self.layers.iter().enumerate() {
            if layer.inputs == 0 || layer.outputs == 0 {
                return mismatch(format!("layer {n} has no inputs or outputs"));
            }
            if layer.weight.len() != layer.inputs * layer.outputs {
                return mismatch(format!(
                    "layer {n}'s weight isn't {}×{}",
                    layer.outputs, layer.inputs
                ));
            }
            if layer
                .bias
                .as_ref()
                .is_some_and(|b| b.len() != layer.outputs)
            {
                return mismatch(format!("layer {n}'s bias isn't {} long", layer.outputs));
            }
            if n > 0 && self.layers[n - 1].outputs != layer.inputs {
                return mismatch(format!(
                    "layer {} gives {} outputs, layer {n} takes {}",
                    n - 1,
                    self.layers[n - 1].outputs,
                    layer.inputs
                ));
            }
        }
        let outputs = std::iter::once(self.density_output).chain(self.color_outputs);
        if outputs.clone().any(|o| o >= last.outputs) {
            return mismatch(format!(
                "outputs {:?} past the last layer's {}",
                outputs.collect::<Vec<_>>(),
                last.outputs
            ));
        }
        if !(self.radius.is_finite() && self.radius > 0.0) {
            return mismatch(format!("radius {}; a positive number", self.radius));
        }
        Ok(())
    }

    /// Checks that `triplane` is one this decoder reads: the same radius, and as many features
    /// as the first layer takes.
    pub(crate) fn check_triplane(&self, triplane: &TriplaneView<'_>) -> Result<(), FieldError> {
        self.check()?;
        if (self.radius - triplane.radius()).abs() > 1e-6 {
            return Err(FieldError::Mismatch(format!(
                "the decoder's radius is {}, the triplane's {}",
                self.radius,
                triplane.radius()
            )));
        }
        let features = self.features(triplane);
        if self.layers[0].inputs != features {
            return Err(FieldError::Mismatch(format!(
                "the first layer takes {} inputs; a {}-channel triplane gives {features} by {:?}",
                self.layers[0].inputs,
                triplane.channels(),
                self.reduction
            )));
        }
        Ok(())
    }

    /// The first layer's width for `triplane`.
    pub(crate) fn features(&self, triplane: &TriplaneView<'_>) -> usize {
        match self.reduction {
            FeatureReduction::Concat => 3 * triplane.channels(),
            FeatureReduction::Mean => triplane.channels(),
        }
    }

    /// The widest of the layers' inputs and outputs.
    pub(crate) fn width(&self) -> usize {
        self.layers
            .iter()
            .map(|l| l.inputs.max(l.outputs))
            .max()
            .unwrap_or(0)
    }

    /// The decoder's answer at `point`, in model units (−radius..radius).
    /// `triplane` is a [`crate::Triplane`] or a [`TriplaneView`] of the host's numbers.
    pub fn query<'t>(
        &self,
        triplane: impl Into<TriplaneView<'t>>,
        point: [f32; 3],
    ) -> Result<Sample, FieldError> {
        let triplane = &triplane.into();
        self.check_triplane(triplane)?;
        let mut scratch = Scratch::new(self, triplane);
        let out = scratch.run(self, triplane, normalized(point, self.radius));
        let color = self.color_outputs.map(|o| {
            if self.color_sigmoid {
                1.0 / (1.0 + (-out[o]).exp())
            } else {
                out[o]
            }
        });
        Ok(Sample {
            density: self
                .density_activation
                .apply(out[self.density_output] + self.density_bias),
            color,
        })
    }
}

/// A point in −radius..radius scaled to −1..1, as `scale_tensor` does it in `f32`.
fn normalized(point: [f32; 3], radius: f32) -> [f32; 3] {
    point.map(|p| (p - (-radius)) / (radius - (-radius)) * 2.0 + (-1.0))
}

/// One thread's buffers.
struct Scratch {
    samples: Vec<f32>,
    a: Vec<f32>,
    b: Vec<f32>,
}

impl Scratch {
    fn new(decoder: &Decoder, triplane: &TriplaneView<'_>) -> Scratch {
        let width = decoder.width().max(3 * triplane.channels());
        Scratch {
            samples: vec![0.0; 3 * triplane.channels()],
            a: vec![0.0; width],
            b: vec![0.0; width],
        }
    }

    /// The last layer's outputs at `g` (already in −1..1).
    fn run(&mut self, decoder: &Decoder, triplane: &TriplaneView<'_>, g: [f32; 3]) -> &[f32] {
        triplane.sample_into(g, &mut self.samples);
        let c = triplane.channels();
        match decoder.reduction {
            FeatureReduction::Concat => self.a[..3 * c].copy_from_slice(&self.samples),
            FeatureReduction::Mean => {
                for ch in 0..c {
                    let s = &self.samples;
                    self.a[ch] = (s[ch] + s[c + ch] + s[2 * c + ch]) / 3.0;
                }
            }
        }
        for layer in &decoder.layers {
            for o in 0..layer.outputs {
                let row = &layer.weight[o * layer.inputs..(o + 1) * layer.inputs];
                let mut sum = layer.bias.as_ref().map_or(0.0, |b| b[o]);
                for (w, x) in row.iter().zip(&self.a[..layer.inputs]) {
                    sum += w * x;
                }
                self.b[o] = layer.activation.apply(sum);
            }
            std::mem::swap(&mut self.a, &mut self.b);
        }
        &self.a[..decoder.layers.last().map_or(0, |l| l.outputs)]
    }
}

/// `torch.linspace(0, 1, n)[i]`, which steps up from 0 for the first half and down from 1 for
/// the second.
pub(crate) fn linspace01(i: usize, n: usize) -> f32 {
    let step = 1.0f32 / (n - 1) as f32;
    if i < n / 2 {
        i as f32 * step
    } else {
        1.0 - (n - 1 - i) as f32 * step
    }
}

/// The grid point `index` of an n³ grid over −radius..radius, scaled to −1..1 for sampling:
/// TripoSR's grid vertices (linspace(0, 1, n), "ij"), scaled to the radius and back.
pub(crate) fn grid_point(i: usize, n: usize, radius: f32) -> f32 {
    let t = linspace01(i, n);
    // scale_tensor from (0, 1) to (−radius, radius).
    let p = (t - 0.0) / (1.0 - 0.0) * (radius - (-radius)) + (-radius);
    normalized([p; 3], radius)[0]
}

/// The largest grid decoded: 512³ is 512 MiB of densities, already more than a phone app can
/// spare beside the model.
pub const MAX_RESOLUTION: usize = 512;

/// How to decode a triplane into a grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecodeOptions {
    /// Grid points per side, 2 to [`MAX_RESOLUTION`] (TripoSR: 256).
    pub resolution: usize,
    /// The density at the surface; `None` for the decoder's own [`Meshing::iso_level`].
    pub iso_level: Option<f32>,
    /// The most memory the decode may take, in bytes, checked before anything is allocated;
    /// `None` for no limit. The host sets it from what the device can spare: Sampo3D knows no
    /// device's numbers.
    pub memory_budget: Option<u64>,
}

impl DecodeOptions {
    /// A `resolution`³ grid at the decoder's iso level, with no memory limit.
    pub fn resolution(resolution: usize) -> DecodeOptions {
        DecodeOptions {
            resolution,
            iso_level: None,
            memory_budget: None,
        }
    }
}

/// [`FieldError::OverMemoryBudget`] when `needed` is over `budget`.
pub(crate) fn check_budget(needed: u64, budget: Option<u64>) -> Result<(), FieldError> {
    match budget {
        Some(budget) if needed > budget => Err(FieldError::OverMemoryBudget { needed, budget }),
        _ => Ok(()),
    }
}

/// The CPU reference's peak memory for a `resolution`³ grid: the densities, plus each thread's
/// buffers.
pub fn cpu_decode_peak_bytes<'t>(
    triplane: impl Into<TriplaneView<'t>>,
    decoder: &Decoder,
    resolution: usize,
) -> u64 {
    let triplane = triplane.into();
    let n = resolution as u64;
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()) as u64;
    let scratch =
        (2 * decoder.width().max(3 * triplane.channels()) + 3 * triplane.channels()) as u64 * 4;
    n * n * n * 4 + n * 4 + threads * scratch
}

/// The CPU reference: `decoder`'s density at every point of a grid over −radius..radius
/// (TripoSR's `extract_mesh`), on every core. Denser is inside. Refused before allocating when
/// [`cpu_decode_peak_bytes`] is over the budget. `triplane` is a [`crate::Triplane`] or a
/// [`TriplaneView`] of the host's numbers, read in place.
pub fn decode<'t>(
    triplane: impl Into<TriplaneView<'t>>,
    decoder: &Decoder,
    options: &DecodeOptions,
) -> Result<FieldGrid, FieldError> {
    let triplane = &triplane.into();
    decoder.check_triplane(triplane)?;
    let level = resolve_level(decoder, options.iso_level)?;
    check_resolution(options.resolution)?;
    let n = options.resolution;
    check_budget(
        cpu_decode_peak_bytes(triplane, decoder, n),
        options.memory_budget,
    )?;
    let coordinates: Vec<f32> = (0..n).map(|i| grid_point(i, n, decoder.radius)).collect();
    let mut values = vec![0.0f32; n * n * n];
    let threads = std::thread::available_parallelism()
        .map_or(1, |t| t.get())
        .min(n);
    let layers_per_thread = n.div_ceil(threads);
    std::thread::scope(|scope| {
        for (chunk, out) in values.chunks_mut(layers_per_thread * n * n).enumerate() {
            let coordinates = &coordinates;
            scope.spawn(move || {
                let mut scratch = Scratch::new(decoder, triplane);
                for (index, value) in out.iter_mut().enumerate() {
                    let index = chunk * layers_per_thread * n * n + index;
                    let g = [
                        coordinates[index / (n * n)],
                        coordinates[index / n % n],
                        coordinates[index % n],
                    ];
                    let raw = scratch.run(decoder, triplane, g)[decoder.density_output];
                    *value = decoder.density_activation.apply(raw + decoder.density_bias);
                }
            });
        }
    });
    let r = f64::from(decoder.radius);
    FieldGrid::new([n; 3], [-r; 3], [r; 3], values, level, Inside::Greater)
}

pub(crate) fn resolve_level(decoder: &Decoder, iso_level: Option<f32>) -> Result<f32, FieldError> {
    let level = iso_level.or(decoder.meshing.iso_level).ok_or_else(|| {
        FieldError::BadOption("no iso level: the decoder's manifest has none, so pass one".into())
    })?;
    if level.is_finite() {
        Ok(level)
    } else {
        Err(FieldError::BadOption(format!(
            "iso level {level}; a finite number"
        )))
    }
}

pub(crate) fn check_resolution(resolution: usize) -> Result<(), FieldError> {
    if (2..=MAX_RESOLUTION).contains(&resolution) {
        Ok(())
    } else {
        Err(FieldError::BadOption(format!(
            "resolution {resolution}; 2 to {MAX_RESOLUTION}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linspace_matches_torch() {
        // torch.linspace(0, 1, 5): 0, 0.25, 0.5, 0.75, 1, the end exact.
        let v: Vec<f32> = (0..5).map(|i| linspace01(i, 5)).collect();
        assert_eq!(v, [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(linspace01(255, 256), 1.0);
        assert_eq!(grid_point(0, 256, 0.87), -1.0);
        assert_eq!(grid_point(255, 256, 0.87), 1.0);
    }

    #[test]
    fn activations_match_pytorch() {
        assert_eq!(DensityActivation::Softplus.apply(30.0), 30.0);
        assert!((DensityActivation::Softplus.apply(0.0) - std::f32::consts::LN_2).abs() < 1e-7);
        assert!((Activation::Silu.apply(1.0) - 0.731_058_6).abs() < 1e-6);
        assert_eq!(Activation::Relu.apply(-2.0), 0.0);
    }
}
