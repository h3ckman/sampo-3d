// SPDX-License-Identifier: MPL-2.0
//! The device and queue every view shares, and the errors the renderer reports.

use std::fmt;

use crate::memory::{self, GpuMemory, GpuMemoryBudget, ProcessMemoryLimit};

/// Why something couldn't be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No GPU, or one without what the renderer needs.
    Unavailable(String),
    /// The arguments don't describe a valid mesh, layer or frame.
    InvalidArgument(String),
    /// More GPU memory than the device allows or has.
    OutOfMemory(String),
    /// The surface went away (the window closed or the app went to the background).
    SurfaceLost(String),
    /// Anything else the GPU reported.
    Gpu(String),
    /// Bigger than the device or the format holds: the message names the size and the limit.
    TooLarge(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable(m) => write!(f, "GPU unavailable: {m}"),
            Error::InvalidArgument(m) => write!(f, "invalid argument: {m}"),
            Error::OutOfMemory(m) => write!(f, "out of GPU memory: {m}"),
            Error::SurfaceLost(m) => write!(f, "surface lost: {m}"),
            Error::Gpu(m) => write!(f, "GPU error: {m}"),
            Error::TooLarge(m) => write!(f, "too large: {m}"),
        }
    }
}

impl std::error::Error for Error {}

/// Depth for every pass.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The pick pass's targets: the id under the pixel and the world point there.
pub const PICK_ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
pub const PICK_POINT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const SAMPLE_COUNT: u32 = 4;

/// What a GPU offers, as the renderer opened it: [`Context::gpu_facts`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuFacts {
    /// The adapter's name, such as "Apple M3 Max".
    pub adapter_name: String,
    /// The graphics API wgpu drives it through.
    pub backend: wgpu::Backend,
    /// The largest buffer the renderer's device may make, in bytes.
    pub max_buffer_size: u64,
    /// The largest storage buffer a shader may bind, in bytes.
    pub max_storage_buffer_binding_size: u64,
    /// Whether the adapter supports 16-bit floats in shaders (`SHADER_F16`).
    pub supports_shader_f16: bool,
}

/// The device, the queue and the frame bind group layout every layer's pipelines start from.
/// Make one per process and share it.
pub struct Context {
    // Surfaces are made from it on Apple platforms; elsewhere, so far, only offscreen targets.
    #[cfg_attr(not(target_vendor = "apple"), allow(dead_code))]
    pub(crate) instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    frame_layout: wgpu::BindGroupLayout,
    memory_budget: Option<GpuMemoryBudget>,
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context")
            .field("adapter", &self.adapter.get_info().name)
            .finish_non_exhaustive()
    }
}

impl Context {
    /// Finds a GPU and sets it up (tens of milliseconds: off the main thread).
    ///
    /// `process_limit` is the app's memory limit as the host measured it at launch, on iOS;
    /// `None` on the Mac. It caps the GPU memory budget: see [`crate::memory`] and
    /// [`Context::memory_budget`]. On a backend other than Metal a limit is refused.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_blocking(process_limit: Option<ProcessMemoryLimit>) -> Result<Context, Error> {
        pollster::block_on(Context::new(process_limit))
    }

    /// [`Context::new_blocking`], awaited.
    pub async fn new(process_limit: Option<ProcessMemoryLimit>) -> Result<Context, Error> {
        Context::with_limits(process_limit, |_| {}).await
    }

    /// A context whose device takes the limits below, adjusted by `adjust` (tests lower them).
    pub(crate) async fn with_limits(
        process_limit: Option<ProcessMemoryLimit>,
        adjust: impl FnOnce(&mut wgpu::Limits),
    ) -> Result<Context, Error> {
        let (instance, adapter, memory_budget) = open_adapter(process_limit).await?;
        let supported = adapter.limits();
        // Modest defaults every target meets, with the adapter's own texture and buffer sizes
        // (big iPad drawables, plates of millions of triangles or moves) and its own binding
        // alignments: photo to 3D binds a host's buffer at the offset the GPU allows, 32 bytes
        // on Apple GPUs (h3ckman/sampo-3d#94); the layers' 256-byte object stride is a multiple
        // of any of them.
        let mut limits = wgpu::Limits {
            max_storage_buffer_binding_size: supported.max_storage_buffer_binding_size,
            max_buffer_size: supported.max_buffer_size,
            ..wgpu::Limits::downlevel_defaults()
                .using_resolution(supported.clone())
                .using_alignment(supported.clone())
        };
        adjust(&mut limits);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Sampo3D"),
                // 16-bit floats in shaders where the adapter has them (every Apple GPU), so photo
                // to 3D's decoder can share this device and its memory budget (h3ckman/sampo-3d#94).
                required_features: adapter.features() & wgpu::Features::SHADER_F16,
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                trace: wgpu::Trace::Off,
                ..Default::default()
            })
            .await
            .map_err(|e| Error::Unavailable(e.to_string()))?;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        Ok(Context {
            instance,
            adapter,
            device,
            queue,
            frame_layout,
            memory_budget,
        })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    /// Group 0 of every layer's pipelines: the frame (`crate::FRAME_WGSL`).
    pub fn frame_layout(&self) -> &wgpu::BindGroupLayout {
        &self.frame_layout
    }

    /// What this GPU offers, as the renderer opened it (forge's 3D memory plan, question 1's
    /// `GPUFacts`): the buffer limits of the device the renderer holds, and whether the adapter
    /// supports 16-bit floats in shaders.
    pub fn gpu_facts(&self) -> GpuFacts {
        let info = self.adapter.get_info();
        let limits = self.device.limits();
        GpuFacts {
            adapter_name: info.name,
            backend: info.backend,
            max_buffer_size: limits.max_buffer_size,
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
            supports_shader_f16: self.adapter.features().contains(wgpu::Features::SHADER_F16),
        }
    }

    /// The GPU memory budget the device was opened with, on Metal: the cap, Metal's own
    /// figure, and the thresholds that put 90 % and 96 % at the cap ([`crate::memory`]).
    /// `None` on other backends, where the thresholds are 90 % and 96 % of the backend's own
    /// budget, and on the iOS Simulator, whose Metal reports no working set (wgpu's default
    /// thresholds, none).
    pub fn memory_budget(&self) -> Option<GpuMemoryBudget> {
        self.memory_budget
    }

    /// What the device's buffers and textures hold in GPU memory now, from wgpu's counters.
    /// [`Error::Unavailable`] in a build without the `memory-counters` feature, where wgpu
    /// doesn't count, and on the iOS Simulator, whose Metal reports a size of 0 for every
    /// buffer and texture the counters add up.
    pub fn gpu_memory(&self) -> Result<GpuMemory, Error> {
        #[cfg(feature = "memory-counters")]
        {
            // On Metal only the Simulator opens without a budget (`open_adapter`). Not decided
            // from a count of 0, which a real device can hold.
            if cfg!(target_vendor = "apple") && self.memory_budget.is_none() {
                return Err(Error::Unavailable(
                    "wgpu's memory counters: the iOS Simulator's Metal reports no buffer or \
                     texture sizes"
                        .into(),
                ));
            }
            let hal = self.device.get_internal_counters().hal;
            let bytes = |name: &str, count: isize| {
                u64::try_from(count)
                    .map_err(|_| Error::Gpu(format!("wgpu counted {count} bytes of {name}")))
            };
            Ok(GpuMemory {
                buffers: bytes("buffers", hal.buffer_memory.read())?,
                textures: bytes("textures", hal.texture_memory.read())?,
            })
        }
        #[cfg(not(feature = "memory-counters"))]
        Err(Error::Unavailable(
            "wgpu's memory counters: built without the memory-counters feature".into(),
        ))
    }

    /// The GPU and API, such as "Apple M3 Max (Metal)".
    pub fn adapter_description(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }

    /// Waits until the GPU has finished everything submitted so far.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait_idle(&self) -> Result<(), Error> {
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map(|_| ())
            .map_err(|e| Error::Gpu(e.to_string()))
    }

    /// 4 where the colour format and depth support it, else 1.
    pub(crate) fn sample_count(&self, format: wgpu::TextureFormat) -> u32 {
        let color = self.adapter.get_texture_format_features(format).flags;
        let depth = self.adapter.get_texture_format_features(DEPTH_FORMAT).flags;
        if color.sample_count_supported(SAMPLE_COUNT) && depth.sample_count_supported(SAMPLE_COUNT)
        {
            SAMPLE_COUNT
        } else {
            1
        }
    }

    /// Runs `body`, turning the GPU errors it causes into an [`Error`].
    pub fn checked<T>(&self, body: impl FnOnce() -> T) -> Result<T, Error> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let value = body();
        let validation = validation.pop();
        let memory = memory.pop();
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(error) = pollster::block_on(memory) {
                return Err(Error::OutOfMemory(error.to_string()));
            }
            if let Some(error) = pollster::block_on(validation) {
                return Err(Error::Gpu(error.to_string()));
            }
        }
        #[cfg(target_arch = "wasm32")]
        drop((validation, memory));
        Ok(value)
    }
}

/// An instance whose adapters take `thresholds`, and its high-performance adapter.
async fn request_adapter(
    thresholds: wgpu::MemoryBudgetThresholds,
) -> Result<(wgpu::Instance, wgpu::Adapter), Error> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor.memory_budget_thresholds = thresholds;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|e| Error::Unavailable(e.to_string()))?;
    Ok((instance, adapter))
}

/// The instance and adapter on Metal, with thresholds at 90 % and 96 % of the cap. wgpu takes
/// the thresholds when it makes the instance, and Metal's figure comes from the adapter's
/// device, so a first adapter, without thresholds, reads the figure.
///
/// The iOS Simulator's Metal reports a working set of 0: with no process limit, its first
/// adapter is the one opened, with wgpu's default thresholds and no budget
/// ([`Context::memory_budget`] is `None`). A process limit there is refused, as there's no
/// figure to scale it against.
#[cfg(target_vendor = "apple")]
async fn open_adapter(
    process_limit: Option<ProcessMemoryLimit>,
) -> Result<(wgpu::Instance, wgpu::Adapter, Option<GpuMemoryBudget>), Error> {
    let (probe_instance, probe) = request_adapter(wgpu::MemoryBudgetThresholds::default()).await?;
    let working_set = memory::metal_working_set(&probe)?;
    let Some(budget) = memory::metal_budget(working_set, process_limit)? else {
        return Ok((probe_instance, probe, None));
    };
    let probed = probe.get_info();
    drop((probe, probe_instance));
    let (instance, adapter) = request_adapter(budget.thresholds).await?;
    let opened = adapter.get_info();
    let opened_working_set = memory::metal_working_set(&adapter)?;
    if (opened.vendor, opened.device, &opened.name) != (probed.vendor, probed.device, &probed.name)
        || opened_working_set != working_set
    {
        return Err(Error::Unavailable(format!(
            "the GPU read as {} with a working set of {working_set} bytes opened as {} with \
             {opened_working_set}",
            probed.name, opened.name
        )));
    }
    Ok((instance, adapter, Some(budget)))
}

/// The instance and adapter elsewhere, with thresholds at 90 % and 96 % of the backend's own
/// budget. A process limit is refused: Sampo3D reads no budget but Metal's to scale.
#[cfg(not(target_vendor = "apple"))]
async fn open_adapter(
    process_limit: Option<ProcessMemoryLimit>,
) -> Result<(wgpu::Instance, wgpu::Adapter, Option<GpuMemoryBudget>), Error> {
    if let Some(limit) = process_limit {
        return Err(Error::InvalidArgument(format!(
            "a process memory limit ({} bytes) applies on Metal only",
            limit.bytes()
        )));
    }
    let (instance, adapter) = request_adapter(memory::BACKEND_THRESHOLDS).await?;
    Ok((instance, adapter, None))
}
