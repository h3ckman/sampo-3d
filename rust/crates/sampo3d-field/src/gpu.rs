// SPDX-License-Identifier: MPL-2.0
//! The decoder as a wgpu compute shader (decode.wgsl), Sampo3D's first compute pipeline. It
//! evaluates the grid in slabs of x-layers, each sized to fit the adapter's buffer limits, so a
//! 256³ grid never needs one giant buffer. Where the adapter has `SHADER_F16`, weights and
//! hidden values can be stored in 16 bits (sums stay 32-bit); elsewhere everything is 32-bit.
//!
//! It takes a device the caller passes in ([`GpuDecoder::with_device`]) or opens its own
//! ([`GpuDecoder::new`]); it never touches the renderer's context.

use std::sync::Mutex;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::decoder::{FeatureReduction, check_budget, check_resolution, resolve_level};
use crate::safetensors::f32_to_f16;
use crate::{DecodeOptions, Decoder, FieldError, FieldGrid, Inside, Triplane};

const SHADER: &str = include_str!("decode.wgsl");

/// Grid points per dispatch at most, so one submission stays short (a GPU watchdog may kill a
/// long one).
const MAX_POINTS_PER_SLAB: u64 = 1 << 21;

/// How the shader stores weights and hidden values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    /// 16-bit where the adapter has `SHADER_F16`, else 32-bit.
    Automatic,
    /// 32-bit everywhere: matches the CPU reference most closely.
    F32,
    /// 16-bit storage with 32-bit sums; an error where the adapter can't.
    F16,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    resolution: u32,
    first_layer: u32,
    points: u32,
    channels: u32,
    rows: u32,
    columns: u32,
    pad0: [u32; 2],
    plane_axes: [u32; 4],
    plane2_axes: [u32; 4],
    radius: f32,
    density_bias: f32,
    density_activation: u32,
    pad1: u32,
}

/// The decoder on a GPU.
pub struct GpuDecoder {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: String,
    precision: Precision,
    /// Whether 16-bit storage is on the table: asked for (or automatic) and the device has it.
    half: bool,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    /// Compiled pipelines by their source: one per decoder shape.
    pipelines: Mutex<Vec<(String, wgpu::ComputePipeline)>>,
}

impl std::fmt::Debug for GpuDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuDecoder")
            .field("adapter", &self.adapter)
            .field("half", &self.half)
            .finish_non_exhaustive()
    }
}

fn gpu_error(e: impl std::fmt::Display) -> FieldError {
    FieldError::Gpu(e.to_string())
}

impl GpuDecoder {
    /// Opens the high-performance GPU (tens of milliseconds: off the main thread).
    /// [`FieldError::Gpu`] when there's none.
    pub fn new(precision: Precision) -> Result<GpuDecoder, FieldError> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(
                wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
            );
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    force_fallback_adapter: false,
                    compatible_surface: None,
                    apply_limit_buckets: false,
                })
                .await
                .map_err(gpu_error)?;
            let has_half = adapter.features().contains(wgpu::Features::SHADER_F16);
            if precision == Precision::F16 && !has_half {
                return Err(FieldError::Gpu(format!(
                    "{} has no SHADER_F16, so 16-bit precision isn't available",
                    adapter.get_info().name
                )));
            }
            let features = if has_half && precision != Precision::F32 {
                wgpu::Features::SHADER_F16
            } else {
                wgpu::Features::empty()
            };
            let supported = adapter.limits();
            let limits = wgpu::Limits {
                max_storage_buffer_binding_size: supported.max_storage_buffer_binding_size,
                max_buffer_size: supported.max_buffer_size,
                ..wgpu::Limits::downlevel_defaults().using_resolution(supported.clone())
            };
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("Sampo3D field"),
                    required_features: features,
                    required_limits: limits,
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    trace: wgpu::Trace::Off,
                    ..Default::default()
                })
                .await
                .map_err(gpu_error)?;
            let info = adapter.get_info();
            GpuDecoder::with_device(
                device,
                queue,
                precision,
                format!("{} ({:?})", info.name, info.backend),
            )
        })
    }

    /// On a device the caller opened, named `adapter` in reports. 16-bit needs the device to
    /// have been opened with `SHADER_F16`.
    pub fn with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        precision: Precision,
        adapter: String,
    ) -> Result<GpuDecoder, FieldError> {
        let has_half = device.features().contains(wgpu::Features::SHADER_F16);
        let half = match precision {
            Precision::F32 => false,
            Precision::Automatic => has_half,
            Precision::F16 if has_half => true,
            Precision::F16 => {
                return Err(FieldError::Gpu(
                    "the device wasn't opened with SHADER_F16".into(),
                ));
            }
        };
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("field decoder"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, read),
                entry(2, read),
                entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("field decoder"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        Ok(GpuDecoder {
            device,
            queue,
            adapter,
            precision,
            half,
            layout,
            pipeline_layout,
            pipelines: Mutex::new(Vec::new()),
        })
    }

    /// The adapter's name and backend.
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// Whether this decoder may store weights and hidden values in 16 bits: 16-bit or
    /// automatic precision on a device with `SHADER_F16`. [`GpuDecoder::uses_half`] says whether
    /// a given decode does.
    pub fn supports_half(&self) -> bool {
        self.half
    }

    /// Whether decoding `triplane` with `decoder` stores 16-bit values: only where this decoder
    /// supports it and every weight, bias and triplane value fits in 16 bits (at most 65504 in
    /// size, where larger values would become infinity). Automatic precision falls back to
    /// 32-bit when they don't fit; 16-bit precision fails with [`FieldError::Gpu`].
    pub fn uses_half(&self, triplane: &Triplane, decoder: &Decoder) -> Result<bool, FieldError> {
        if !self.half {
            return Ok(false);
        }
        let fits = |v: &f32| v.is_finite() && v.abs() <= 65504.0;
        let weights_fit = decoder.layers.iter().all(|l| {
            l.weight.iter().all(fits) && l.bias.as_ref().is_none_or(|b| b.iter().all(fits))
        });
        let fit = weights_fit && triplane.values().iter().all(fits);
        match (fit, self.precision) {
            (true, _) => Ok(true),
            (false, Precision::F16) => Err(FieldError::Gpu(
                "a weight or triplane value is larger than 16 bits hold (65504), so 16-bit \
                 precision would turn it into infinity; use 32-bit or automatic precision"
                    .into(),
            )),
            (false, _) => Ok(false),
        }
    }

    /// Slabs of x-layers that fit the device's buffer limits, and their size in bytes.
    fn slabs(&self, resolution: usize) -> Result<(u64, u64), FieldError> {
        let n = resolution as u64;
        let limits = self.device.limits();
        let largest = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let layer_bytes = n * n * 4;
        let layers = (largest / layer_bytes)
            .min((MAX_POINTS_PER_SLAB / (n * n)).max(1))
            .min(n);
        if layers == 0 {
            return Err(FieldError::Gpu(format!(
                "one {n}² layer of the grid ({layer_bytes} bytes) is more than this GPU's buffers \
                 hold ({largest} bytes)"
            )));
        }
        Ok((layers, layers * layer_bytes))
    }

    /// The decode's peak memory for a `resolution`³ grid: the densities read back, the slab's
    /// buffer and its readback copy, the triplane and the weights (on Apple GPUs, all of it is
    /// the app's memory).
    pub fn decode_peak_bytes(
        &self,
        triplane: &Triplane,
        decoder: &Decoder,
        resolution: usize,
    ) -> Result<u64, FieldError> {
        let n = resolution as u64;
        let (_, slab_bytes) = self.slabs(resolution)?;
        let weights: u64 = decoder
            .layers
            .iter()
            .map(|l| ((l.inputs.div_ceil(4) * 4 + 1) * l.outputs.div_ceil(4) * 4) as u64 * 4)
            .sum();
        Ok(n * n * n * 4 + 2 * slab_bytes + triplane.values().len() as u64 * 4 + weights)
    }

    fn pipeline(&self, source: String) -> wgpu::ComputePipeline {
        let mut pipelines = self.pipelines.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = pipelines.iter().find(|(s, _)| *s == source) {
            return p.clone();
        }
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("decode.wgsl"),
                source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
            });
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("field decoder"),
                layout: Some(&self.pipeline_layout),
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        pipelines.push((source, pipeline.clone()));
        pipeline
    }

    /// `decoder`'s density at every point of a grid over −radius..radius, as [`crate::decode`]
    /// computes it on the CPU, within float rounding (32-bit) or 16-bit storage's rounding.
    /// Every buffer is sized against the device's limits, and the whole against the budget,
    /// before anything is allocated: on Metal, wgpu 31 panics on an oversized buffer and can't
    /// report running out of memory.
    pub fn decode(
        &self,
        triplane: &Triplane,
        decoder: &Decoder,
        options: &DecodeOptions,
    ) -> Result<FieldGrid, FieldError> {
        decoder.check_triplane(triplane)?;
        let level = resolve_level(decoder, options.iso_level)?;
        check_resolution(options.resolution)?;
        let resolution = options.resolution;
        let n = resolution as u64;
        let half = self.uses_half(triplane, decoder)?;
        let (slab_layers, slab_bytes) = self.slabs(resolution)?;
        check_budget(
            self.decode_peak_bytes(triplane, decoder, resolution)?,
            options.memory_budget,
        )?;
        let (weights, source) = shader(
            decoder,
            decoder.features(triplane),
            triplane.channels(),
            half,
        );
        let weight_bytes: Vec<u8> = if half {
            let halves: Vec<u16> = weights.iter().map(|&w| f32_to_f16(w)).collect();
            bytemuck::cast_slice(&halves).to_vec()
        } else {
            bytemuck::cast_slice(&weights).to_vec()
        };
        let limits = self.device.limits();
        let largest = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        for (what, bytes) in [
            ("the triplane", (triplane.values().len() * 4) as u64),
            ("the weights", weight_bytes.len() as u64),
        ] {
            if bytes > largest {
                return Err(FieldError::Gpu(format!(
                    "{what} ({bytes} bytes) is more than this GPU's buffers hold ({largest} bytes)"
                )));
            }
        }

        let device = &self.device;
        let storage = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let triplane_buffer = storage("triplane", bytemuck::cast_slice(triplane.values()));
        let weight_buffer = storage("weights", &weight_bytes);
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("density"),
            size: slab_bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("density readback"),
            size: slab_bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("field decoder"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: triplane_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: weight_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let pipeline = self.pipeline(source);
        let axes = triplane
            .planes()
            .map(|p| [p.columns.index() as u32, p.rows.index() as u32]);

        let mut values = Vec::with_capacity((n * n * n) as usize);
        let mut first = 0u64;
        while first < n {
            let count = slab_layers.min(n - first);
            let points = count * n * n;
            let params = Params {
                resolution: n as u32,
                first_layer: first as u32,
                points: points as u32,
                channels: triplane.channels() as u32,
                rows: triplane.rows() as u32,
                columns: triplane.columns() as u32,
                pad0: [0; 2],
                plane_axes: [axes[0][0], axes[0][1], axes[1][0], axes[1][1]],
                plane2_axes: [axes[2][0], axes[2][1], 0, 0],
                radius: decoder.radius,
                density_bias: decoder.density_bias,
                density_activation: decoder.density_activation.code(),
                pad1: 0,
            };
            self.queue
                .write_buffer(&params_buffer, 0, bytemuck::bytes_of(&params));
            let groups = points.div_ceil(64);
            let x = groups.min(u64::from(limits.max_compute_workgroups_per_dimension));
            let y = groups.div_ceil(x);
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("field decoder"),
            });
            {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("field decoder"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.dispatch_workgroups(x as u32, y as u32, 1);
            }
            encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, points * 4);
            self.queue.submit([encoder.finish()]);
            let slice = readback.slice(..points * 4);
            let (sender, receiver) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .map_err(gpu_error)?;
            receiver.recv().map_err(gpu_error)?.map_err(gpu_error)?;
            {
                let mapped = slice.get_mapped_range().map_err(gpu_error)?;
                values.extend_from_slice(bytemuck::cast_slice::<u8, f32>(&mapped));
            }
            readback.unmap();
            first += count;
        }
        let r = f64::from(decoder.radius);
        FieldGrid::new(
            [resolution; 3],
            [-r; 3],
            [r; 3],
            values,
            level,
            Inside::Greater,
        )
    }
}

/// The weights packed for decode.wgsl (each layer's rows as whole vec4s, padded with zeros,
/// then its biases likewise) and the shader written out for this decoder's sizes.
pub(crate) fn shader(
    decoder: &Decoder,
    features: usize,
    channels: usize,
    half: bool,
) -> (Vec<f32>, String) {
    use std::fmt::Write;
    let fours = |n: usize| n.div_ceil(4);
    let mut weights: Vec<f32> = Vec::new();
    let mut network = String::new();
    let last = decoder.layers.len() - 1;
    for (l, layer) in decoder.layers.iter().enumerate() {
        let (inputs4, outputs4) = (fours(layer.inputs), fours(layer.outputs));
        let row = weights.len() / 4;
        for o in 0..outputs4 * 4 {
            for q in 0..inputs4 * 4 {
                let inside = o < layer.outputs && q < layer.inputs;
                weights.push(if inside {
                    layer.weight[o * layer.inputs + q]
                } else {
                    0.0
                });
            }
        }
        let bias = layer.bias.as_ref().map(|b| {
            let at = weights.len() / 4;
            weights.extend((0..outputs4 * 4).map(|o| b.get(o).copied().unwrap_or(0.0)));
            at
        });
        let start = match bias {
            Some(at) => format!("vec4<f32>(weights[{at}u + o4])"),
            None => "vec4<f32>(0.0)".into(),
        };
        let activation = match layer.activation {
            crate::Activation::Silu => "silu(s)",
            crate::Activation::Relu => "relu(s)",
            crate::Activation::None => "s",
        };
        let store = if l == last {
            let (four, lane) = (decoder.density_output / 4, decoder.density_output % 4);
            format!("        if (o4 == {four}u) {{\n            raw = a[{lane}];\n        }}\n")
        } else {
            format!("        h{}[o4] = vec4<S>(a);\n", l + 1)
        };
        if l != last {
            writeln!(network, "    var h{}: array<vec4<S>, {outputs4}>;", l + 1).unwrap();
        }
        write!(
            network,
            "    for (var o4 = 0u; o4 < {outputs4}u; o4++) {{\n\
             \x20       var s = {start};\n\
             \x20       let row = {row}u + o4 * {}u;\n\
             \x20       for (var q = 0u; q < {inputs4}u; q++) {{\n\
             \x20           s += dot4(row, {inputs4}u, q, vec4<f32>(h{l}[q]));\n\
             \x20       }}\n\
             \x20       let a = {activation};\n\
             {store}    }}\n",
            4 * inputs4
        )
        .unwrap();
    }
    if half && !weights.len().is_multiple_of(8) {
        // Whole vec4<f16>s are 8 bytes; keep the buffer a multiple of 16 for every backend.
        weights.resize(weights.len().next_multiple_of(8), 0.0);
    }
    let mean = decoder.reduction == FeatureReduction::Mean;
    let source = SHADER
        .replace("__ENABLE_F16__", if half { "enable f16;" } else { "" })
        .replace("__SCALAR__", if half { "f16" } else { "f32" })
        .replace("__MEAN__", if mean { "true" } else { "false" })
        .replace("__SUMS__", &format!("{}u", if mean { channels } else { 1 }))
        .replace("__FEATURES4__", &format!("{}u", fours(features)))
        .replace("__NETWORK__", network.trim_end());
    (weights, source)
}

#[cfg(test)]
mod tests {
    use super::shader;
    use crate::{Activation, Decoder, DensityActivation, FeatureReduction, Layer, Meshing};

    fn decoder(reduction: FeatureReduction, inputs: usize) -> Decoder {
        let layer = |inputs: usize, outputs: usize, activation| Layer {
            inputs,
            outputs,
            weight: vec![0.5; inputs * outputs],
            bias: Some(vec![0.25; outputs]),
            activation,
        };
        Decoder {
            reduction,
            layers: vec![
                layer(inputs, 64, Activation::Silu),
                layer(64, 64, Activation::Relu),
                layer(64, 4, Activation::None),
            ],
            density_output: 0,
            color_outputs: [1, 2, 3],
            density_bias: -1.0,
            density_activation: DensityActivation::Exp,
            color_sigmoid: true,
            radius: 0.87,
            meshing: Meshing::default(),
        }
    }

    /// The shader parses and validates in both precisions and reductions, with no GPU needed.
    #[test]
    fn the_shader_validates() {
        for (half, reduction, inputs) in [
            (false, FeatureReduction::Concat, 120),
            (true, FeatureReduction::Concat, 120),
            (false, FeatureReduction::Mean, 40),
            (true, FeatureReduction::Mean, 6),
        ] {
            let (weights, source) = shader(&decoder(reduction, inputs), inputs, 40, half);
            // Rows padded to whole fours: 64 rows of 120, 64 of 64, 4 of 64, and the biases.
            if !half && inputs == 120 {
                assert_eq!(weights.len(), 64 * 120 + 64 + 64 * 64 + 64 + 4 * 64 + 4);
            }
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("half {half}: {e:?}"));
        }
    }
}
