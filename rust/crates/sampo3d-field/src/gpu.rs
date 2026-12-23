// SPDX-License-Identifier: MPL-2.0
//! The decoder as a wgpu compute shader (decode.wgsl), Sampo3D's first compute pipeline. It
//! evaluates the grid in slabs of x-layers, each sized to fit the adapter's buffer limits, so a
//! 256³ grid never needs one giant buffer. Where the adapter has `SHADER_F16`, weights and
//! hidden values can be stored in 16 bits (sums stay 32-bit); elsewhere everything is 32-bit.
//!
//! It takes a device the caller passes in ([`GpuDecoder::with_device`], such as the renderer's,
//! so the decode counts against its memory budget) or opens its own ([`GpuDecoder::new`]).
//!
//! The triplane is the host's numbers as they came ([`TriplaneView`]), f32 or f16. On Apple
//! platforms a triplane in the host's Metal buffer ([`TriplaneView::with_metal_buffer`]) is
//! bound in place through wgpu's raw-buffer import; otherwise it's uploaded, the one copy.

use std::sync::Mutex;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::decoder::{FeatureReduction, check_budget, check_resolution, resolve_level};
use crate::safetensors::f32_to_f16;
use crate::{DecodeOptions, Decoder, FieldError, FieldGrid, Inside, Samples, TriplaneView};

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
    /// Whether the device has `SHADER_F16`, so a 16-bit triplane is read as it came.
    device_half: bool,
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
            // Asked for wherever the adapter has it: a 16-bit triplane is read as it came, even
            // at 32-bit precision.
            let features = adapter.features() & wgpu::Features::SHADER_F16;
            let supported = adapter.limits();
            let limits = wgpu::Limits {
                max_storage_buffer_binding_size: supported.max_storage_buffer_binding_size,
                max_buffer_size: supported.max_buffer_size,
                ..wgpu::Limits::downlevel_defaults()
                    .using_resolution(supported.clone())
                    .using_alignment(supported.clone())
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
            device_half: has_half,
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
    pub fn uses_half<'t>(
        &self,
        triplane: impl Into<TriplaneView<'t>>,
        decoder: &Decoder,
    ) -> Result<bool, FieldError> {
        let triplane = triplane.into();
        if !self.half {
            return Ok(false);
        }
        let fits = |v: f32| v.is_finite() && v.abs() <= 65504.0;
        let weights_fit = decoder.layers.iter().all(|l| {
            l.weight.iter().all(|&w| fits(w))
                && l.bias.as_ref().is_none_or(|b| b.iter().all(|&w| fits(w)))
        });
        let fit = weights_fit && triplane.samples().all(fits);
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
    /// A triplane bound from the host's Metal buffer adds nothing: it's the host's memory.
    pub fn decode_peak_bytes<'t>(
        &self,
        triplane: impl Into<TriplaneView<'t>>,
        decoder: &Decoder,
        resolution: usize,
    ) -> Result<u64, FieldError> {
        let triplane = triplane.into();
        let n = resolution as u64;
        let (_, slab_bytes) = self.slabs(resolution)?;
        let weights: u64 = decoder
            .layers
            .iter()
            .map(|l| ((l.inputs.div_ceil(4) * 4 + 1) * l.outputs.div_ceil(4) * 4) as u64 * 4)
            .sum();
        Ok(n * n * n * 4 + 2 * slab_bytes + self.upload_bytes(&triplane) + weights)
    }

    /// Whether the shader reads the triplane as 16-bit: a 16-bit triplane on a device with
    /// `SHADER_F16`. A 16-bit triplane in the host's Metal buffer on a device without it is
    /// refused: reading it would need a copy.
    fn reads_half_triplane(&self, triplane: &TriplaneView<'_>) -> Result<bool, FieldError> {
        let half = matches!(triplane.samples(), Samples::F16(_));
        if half && !self.device_half && Self::bound_in_place(triplane) {
            return Err(FieldError::HostBuffer(
                "a 16-bit triplane in a Metal buffer needs a device with SHADER_F16".into(),
            ));
        }
        Ok(half && self.device_half)
    }

    #[cfg(target_vendor = "apple")]
    fn bound_in_place(triplane: &TriplaneView<'_>) -> bool {
        triplane.metal().is_some()
    }

    #[cfg(not(target_vendor = "apple"))]
    fn bound_in_place(_: &TriplaneView<'_>) -> bool {
        false
    }

    /// Bytes the shader binds for the triplane: its numbers as it reads them, in whole 4 bytes.
    fn binding_bytes(&self, triplane: &TriplaneView<'_>, half: bool) -> u64 {
        let count = triplane.samples().count().0 as u64;
        (count * if half { 2 } else { 4 }).next_multiple_of(4)
    }

    /// Bytes the triplane's upload takes: none when the host's Metal buffer is bound in place.
    fn upload_bytes(&self, triplane: &TriplaneView<'_>) -> u64 {
        if Self::bound_in_place(triplane) {
            return 0;
        }
        let half = matches!(triplane.samples(), Samples::F16(_)) && self.device_half;
        self.binding_bytes(triplane, half)
    }

    /// The buffer the shader reads the triplane from, and where in it: the host's Metal buffer
    /// in place, or an upload of the host's numbers (16-bit widened where the device can't read
    /// them as they are).
    fn triplane_buffer(
        &self,
        triplane: &TriplaneView<'_>,
        half: bool,
    ) -> Result<(wgpu::Buffer, u64), FieldError> {
        #[cfg(target_vendor = "apple")]
        if let Some(metal) = triplane.metal() {
            return self.import(metal);
        }
        let bytes: Vec<u8> = match triplane.samples() {
            Samples::F32(values) => bytemuck::cast_slice(values).to_vec(),
            Samples::F16(values) if half => values
                .iter()
                .flat_map(|h| h.0.to_le_bytes())
                .chain(std::iter::repeat(0))
                .take(self.binding_bytes(triplane, true) as usize)
                .collect(),
            Samples::F16(values) => values
                .iter()
                .flat_map(|h| h.to_f32().to_le_bytes())
                .collect(),
        };
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("triplane"),
                contents: &bytes,
                usage: wgpu::BufferUsages::STORAGE,
            });
        Ok((buffer, 0))
    }

    /// The host's Metal buffer as a wgpu buffer, with no copy, after checking what wgpu can't:
    /// that it's this device's, and that the binding fits it and its offset is aligned.
    #[cfg(target_vendor = "apple")]
    fn import(&self, metal: crate::MetalSamples<'_>) -> Result<(wgpu::Buffer, u64), FieldError> {
        use objc2_metal::MTLDevice as _;
        use wgpu::hal::api::Metal;
        // SAFETY: the guard is only read (the device's registry ID) and destroys nothing.
        let ours = unsafe { self.device.as_hal::<Metal>() }
            .map(|hal| {
                (
                    hal.raw_device().registryID(),
                    hal.raw_device().name().to_string(),
                )
            })
            .ok_or_else(|| FieldError::HostBuffer("the decoder's device isn't Metal".into()))?;
        if metal.device_registry_id() != ours.0 {
            return Err(FieldError::HostBuffer(format!(
                "the buffer is {}'s and the decoder runs on {}; set the model's \
                 preferredMetalDevice to the decoder's device",
                metal.device_name(),
                ours.1
            )));
        }
        let alignment = u64::from(self.device.limits().min_storage_buffer_offset_alignment);
        let offset = metal.offset().0;
        if !offset.is_multiple_of(alignment) {
            return Err(FieldError::HostBuffer(format!(
                "offset {offset} isn't a multiple of {alignment} bytes, as a GPU binding needs"
            )));
        }
        let size = offset + metal.binding_length()?.0;
        // SAFETY: wgpu_hal's `buffer_from_raw` only stores the handle: it takes the +1 retain
        // `retained()` made, and releases it when the buffer is destroyed.
        let raw = unsafe { wgpu::hal::metal::Device::buffer_from_raw(metal.retained()) };
        // SAFETY: `create_buffer_from_hal` asks that the buffer (1) was made by this device: its
        // registry ID matches the device's above; (2) respects the descriptor: `size` is a
        // multiple of 4 (an aligned offset plus a whole-4 binding), not zero, and fits the
        // buffer (`binding_length` checked); STORAGE is the only usage, so wgpu never maps or
        // writes it; and (3) is initialized: it holds the host's numbers, which the caller of
        // `MetalSamples::new` promised are written and stay unwritten while it's borrowed.
        let buffer = unsafe {
            self.device.create_buffer_from_hal::<Metal>(
                raw,
                &wgpu::BufferDescriptor {
                    label: Some("triplane (the host's)"),
                    size,
                    usage: wgpu::BufferUsages::STORAGE,
                    mapped_at_creation: false,
                },
            )
        };
        Ok((buffer, offset))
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
    pub fn decode<'t>(
        &self,
        triplane: impl Into<TriplaneView<'t>>,
        decoder: &Decoder,
        options: &DecodeOptions,
    ) -> Result<FieldGrid, FieldError> {
        let triplane = &triplane.into();
        decoder.check_triplane(triplane)?;
        let level = resolve_level(decoder, options.iso_level)?;
        check_resolution(options.resolution)?;
        let resolution = options.resolution;
        let n = resolution as u64;
        let half = self.uses_half(*triplane, decoder)?;
        let triplane_half = self.reads_half_triplane(triplane)?;
        let (slab_layers, slab_bytes) = self.slabs(resolution)?;
        check_budget(
            self.decode_peak_bytes(*triplane, decoder, resolution)?,
            options.memory_budget,
        )?;
        let (weights, source) = shader(
            decoder,
            decoder.features(triplane),
            triplane.channels(),
            half,
            triplane_half,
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
            ("the triplane", self.binding_bytes(triplane, triplane_half)),
            ("the weights", weight_bytes.len() as u64),
        ] {
            if bytes > largest {
                return Err(FieldError::Gpu(format!(
                    "{what} ({bytes} bytes) is more than this GPU's buffers hold ({largest} bytes)"
                )));
            }
        }

        let device = &self.device;
        // On a device with a memory budget (the renderer's), a creation past it fails here,
        // as an error rather than wgpu's panic.
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let storage = |label, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let (triplane_buffer, triplane_offset) = self.triplane_buffer(triplane, triplane_half)?;
        let triplane_size = wgpu::BufferSize::new(self.binding_bytes(triplane, triplane_half));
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
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &triplane_buffer,
                        offset: triplane_offset,
                        size: triplane_size,
                    }),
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
        let validation = pollster::block_on(validation.pop());
        if let Some(error) = pollster::block_on(memory.pop()) {
            return Err(FieldError::Gpu(format!("out of GPU memory: {error}")));
        }
        if let Some(error) = validation {
            return Err(FieldError::Gpu(error.to_string()));
        }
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
        // Done with the host's buffer: wgpu lets go of it now, not at some later poll.
        drop(bind_group);
        triplane_buffer.destroy();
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
    triplane_half: bool,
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
        .replace(
            "__ENABLE_F16__",
            if half || triplane_half {
                "enable f16;"
            } else {
                ""
            },
        )
        .replace("__TRIPLANE__", if triplane_half { "f16" } else { "f32" })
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
        for (half, triplane_half, reduction, inputs) in [
            (false, false, FeatureReduction::Concat, 120),
            (true, false, FeatureReduction::Concat, 120),
            (false, true, FeatureReduction::Concat, 120),
            (true, true, FeatureReduction::Mean, 6),
            (false, false, FeatureReduction::Mean, 40),
        ] {
            let (weights, source) =
                shader(&decoder(reduction, inputs), inputs, 40, half, triplane_half);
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
