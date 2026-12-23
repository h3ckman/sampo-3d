// SPDX-License-Identifier: MPL-2.0
//! The device and queue every view shares, and the errors the renderer reports.

use std::fmt;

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
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_blocking() -> Result<Context, Error> {
        pollster::block_on(Context::new())
    }

    pub async fn new() -> Result<Context, Error> {
        Context::with_limits(|_| {}).await
    }

    /// A context whose device takes the limits below, adjusted by `adjust` (tests lower them).
    pub(crate) async fn with_limits(
        adjust: impl FnOnce(&mut wgpu::Limits),
    ) -> Result<Context, Error> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| Error::Unavailable(e.to_string()))?;
        let supported = adapter.limits();
        // Modest defaults every target meets, with the adapter's own texture and buffer sizes
        // (big iPad drawables, plates of millions of triangles or moves).
        let mut limits = wgpu::Limits {
            max_storage_buffer_binding_size: supported.max_storage_buffer_binding_size,
            max_buffer_size: supported.max_buffer_size,
            ..wgpu::Limits::downlevel_defaults().using_resolution(supported.clone())
        };
        adjust(&mut limits);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Sampo3D"),
                required_features: wgpu::Features::empty(),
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
