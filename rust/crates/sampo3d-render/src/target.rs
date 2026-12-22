// SPDX-License-Identifier: MPL-2.0
//! Where frames go: a window's surface or an offscreen texture. A target records every layer
//! of a scene into one render pass.

use std::fmt;

use glam::{Mat4, Vec4};

use crate::layer::{CameraState, FrameState, FrameUniforms, TargetFormat};
use crate::scene::Scene;
use crate::{Context, DEPTH_FORMAT, Error, PICK_ID_FORMAT, PICK_POINT_FORMAT};

/// What one frame draws from: the platform camera's matrices.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInput {
    /// World to camera, column-major. Rigid.
    pub view: [f32; 16],
    /// Camera to clip, column-major, depth 0…1.
    pub projection: [f32; 16],
    /// Linear sRGB.
    pub background: [f32; 4],
}

impl Default for FrameInput {
    fn default() -> FrameInput {
        FrameInput {
            view: Mat4::IDENTITY.to_cols_array(),
            projection: Mat4::IDENTITY.to_cols_array(),
            background: [0.08, 0.08, 0.09, 1.0],
        }
    }
}

/// What's under a point: the layer, the object in it (a mesh layer's object id), and the
/// surface point hit, in millimetres.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    /// The layer's id ([`crate::LayerId`]).
    pub layer: u32,
    pub object: u32,
    pub point: [f32; 3],
}

enum Output {
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    Offscreen {
        texture: wgpu::Texture,
    },
}

/// The frame block's buffer and bind group (group 0).
struct FrameBinding {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl FrameBinding {
    fn new(context: &Context) -> FrameBinding {
        let buffer = context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = context
            .device()
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame"),
                layout: context.frame_layout(),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
        FrameBinding { buffer, group }
    }
}

/// The 1×1 targets picking draws into, and the buffer they're read back through.
struct PickTargets {
    id: wgpu::Texture,
    point: wgpu::Texture,
    depth: wgpu::TextureView,
    readback: wgpu::Buffer,
    frame: FrameBinding,
}

/// Where frames go. Each target keeps its own frame binding, so several views can draw one
/// scene.
pub struct Target {
    output: Output,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    samples: u32,
    multisampled: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    frame: FrameBinding,
    pick: Option<PickTargets>,
}

impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Target")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl Target {
    /// Draws into a `CAMetalLayer` that the caller keeps alive as long as the target.
    ///
    /// # Safety
    /// `layer` must point to a `CAMetalLayer`.
    #[cfg(target_vendor = "apple")]
    pub unsafe fn from_metal_layer(
        context: &Context,
        layer: *mut std::ffi::c_void,
        width: u32,
        height: u32,
    ) -> Result<Target, Error> {
        if layer.is_null() {
            return Err(Error::InvalidArgument("no layer".into()));
        }
        // SAFETY: the caller promises a live CAMetalLayer.
        let surface = unsafe {
            context
                .instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .map_err(|e| Error::Unavailable(e.to_string()))?;
        Target::from_surface(context, surface, width, height)
    }

    /// Draws into a surface made by the caller (an `ANativeWindow`, a `<canvas>`, a window).
    pub fn from_surface(
        context: &Context,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Target, Error> {
        let capabilities = surface.get_capabilities(context.adapter());
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|f| f.remove_srgb_suffix() != *f)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or_else(|| Error::Unavailable("the surface offers no format".into()))?;
        // WebGPU canvases offer only linear formats: render through an sRGB view of one.
        let view_format = format.add_srgb_suffix();
        let alpha_mode = if capabilities
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::Opaque)
        {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            capabilities
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: if view_format == format {
                vec![]
            } else {
                vec![view_format]
            },
        };
        context.checked(|| surface.configure(context.device(), &config))?;
        Ok(Target::with_output(
            context,
            Output::Surface { surface, config },
            view_format,
            width,
            height,
        ))
    }

    /// Draws into a texture that [`Target::read_pixels`] reads back.
    pub fn offscreen(context: &Context, width: u32, height: u32) -> Result<Target, Error> {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = context.checked(|| offscreen_texture(context, format, width, height))?;
        Ok(Target::with_output(
            context,
            Output::Offscreen { texture },
            format,
            width,
            height,
        ))
    }

    fn with_output(
        context: &Context,
        output: Output,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Target {
        let samples = context.sample_count(format);
        let (width, height) = (width.max(1), height.max(1));
        let (multisampled, depth) = attachments(context, format, samples, width, height);
        Target {
            output,
            format,
            width,
            height,
            samples,
            multisampled,
            depth,
            frame: FrameBinding::new(context),
            pick: None,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The colour format and sample count layers' pipelines are made for.
    pub fn format(&self) -> TargetFormat {
        TargetFormat {
            color: self.format,
            samples: self.samples,
        }
    }

    pub fn resize(&mut self, context: &Context, width: u32, height: u32) -> Result<(), Error> {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) == (self.width, self.height) {
            return Ok(());
        }
        match &mut self.output {
            Output::Surface { surface, config } => {
                config.width = width;
                config.height = height;
                context.checked(|| surface.configure(context.device(), config))?;
            }
            Output::Offscreen { texture } => {
                *texture =
                    context.checked(|| offscreen_texture(context, self.format, width, height))?;
            }
        }
        (self.multisampled, self.depth) =
            attachments(context, self.format, self.samples, width, height);
        self.width = width;
        self.height = height;
        Ok(())
    }

    fn camera(&self, frame: &FrameInput, narrow: Mat4) -> CameraState {
        let view = Mat4::from_cols_array(&frame.view);
        let projection = Mat4::from_cols_array(&frame.projection);
        CameraState {
            view,
            projection,
            view_projection: narrow * projection * view,
            eye: view.inverse().w_axis.truncate(),
            viewport: [self.width as f32, self.height as f32],
        }
    }

    /// Records every layer of `scene` into one pass and, for a surface, presents it.
    pub fn draw(
        &mut self,
        context: &Context,
        scene: &mut Scene,
        frame: &FrameInput,
    ) -> Result<(), Error> {
        let surface_texture = match &mut self.output {
            Output::Surface { surface, config } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture)
                | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => Some(texture),
                // Skip this frame; the next one tries again.
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    surface.configure(context.device(), config);
                    match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(texture)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => Some(texture),
                        other => return Err(Error::SurfaceLost(format!("{other:?}"))),
                    }
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err(Error::SurfaceLost(
                        "a validation error getting the surface's texture".into(),
                    ));
                }
            },
            Output::Offscreen { .. } => None,
        };
        let view = match (&surface_texture, &self.output) {
            (Some(texture), _) => texture.texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.format),
                ..Default::default()
            }),
            (None, Output::Offscreen { texture }) => texture.create_view(&Default::default()),
            (None, Output::Surface { .. }) => {
                unreachable!("a surface target always has a texture here")
            }
        };
        let camera = self.camera(frame, Mat4::IDENTITY);
        context.queue().write_buffer(
            &self.frame.buffer,
            0,
            bytemuck::bytes_of(&FrameUniforms::new(&camera, scene.volume())),
        );
        let state = FrameState {
            context,
            target: self.format(),
            camera,
            pick_base: 0,
        };
        let order = scene.drawing_order();

        let mut encoder =
            context
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("frame"),
                });
        for &slot in &order {
            scene.layer_at(slot).prepare(&state, &mut encoder);
        }
        {
            let b = frame.background;
            let (attachment, resolve) = match &self.multisampled {
                Some(multisampled) => (multisampled, Some(&view)),
                None => (&view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: attachment,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: b[0] as f64,
                            g: b[1] as f64,
                            b: b[2] as f64,
                            a: 1.0,
                        }),
                        store: if resolve.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for &slot in &order {
                pass.set_bind_group(0, &self.frame.group, &[]);
                scene.layer_at(slot).draw(&state, &mut pass);
            }
        }
        context.queue().submit([encoder.finish()]);
        if let Some(texture) = surface_texture {
            context.queue().present(texture);
        }
        Ok(())
    }

    /// What's under pixel (`x`, `y`) of this target (origin top-left) and the surface point
    /// there, by drawing ids into one pixel. Handles aren't picked: their touch targets are
    /// larger than their shapes, which the platform's hit test knows.
    pub fn pick(
        &mut self,
        context: &Context,
        scene: &mut Scene,
        frame: &FrameInput,
        x: f32,
        y: f32,
    ) -> Result<Option<Pick>, Error> {
        let (w, h) = (self.width as f32, self.height as f32);
        if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) {
            return Ok(None);
        }
        // Scales and shifts clip space so the pixel under the point fills the 1×1 target.
        let cx = 2.0 * (x.floor() + 0.5) / w - 1.0;
        let cy = 1.0 - 2.0 * (y.floor() + 0.5) / h;
        let narrow = Mat4::from_cols(
            Vec4::new(w, 0.0, 0.0, 0.0),
            Vec4::new(0.0, h, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(-cx * w, -cy * h, 0.0, 1.0),
        );
        let camera = self.camera(frame, narrow);
        let pick = self.pick.get_or_insert_with(|| pick_targets(context));
        context.queue().write_buffer(
            &pick.frame.buffer,
            0,
            bytemuck::bytes_of(&FrameUniforms::new(&camera, scene.volume())),
        );
        let id_view = pick.id.create_view(&Default::default());
        let point_view = pick.point.create_view(&Default::default());
        let target = TargetFormat {
            color: PICK_ID_FORMAT,
            samples: 1,
        };
        let mut encoder =
            context
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pick"),
                });
        {
            let clear = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pick"),
                color_attachments: &[clear(&id_view), clear(&point_view)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &pick.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for slot in scene.drawing_order() {
                let state = FrameState {
                    context,
                    target,
                    camera,
                    pick_base: (slot as u32 + 1) << 24,
                };
                pass.set_bind_group(0, &pick.frame.group, &[]);
                scene.layer_at(slot).draw_ids(&state, &mut pass);
            }
        }
        let copy = |offset| wgpu::TexelCopyBufferInfo {
            buffer: &pick.readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(256),
                rows_per_image: None,
            },
        };
        let one = wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        };
        encoder.copy_texture_to_buffer(pick.id.as_image_copy(), copy(0), one);
        encoder.copy_texture_to_buffer(pick.point.as_image_copy(), copy(256), one);
        context.queue().submit([encoder.finish()]);
        let slice = pick.readback.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        context.wait_idle()?;
        receiver
            .recv()
            .map_err(|e| Error::Gpu(e.to_string()))?
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let result = {
            let bytes = slice
                .get_mapped_range()
                .map_err(|e| Error::Gpu(e.to_string()))?;
            let id: u32 = bytemuck::pod_read_unaligned(&bytes[0..4]);
            let point: [f32; 4] = bytemuck::pod_read_unaligned(&bytes[256..272]);
            (id != 0).then_some(Pick {
                layer: id >> 24,
                object: id & 0x00ff_ffff,
                point: [point[0], point[1], point[2]],
            })
        };
        pick.readback.unmap();
        Ok(result)
    }

    /// An offscreen target's pixels: RGBA8, sRGB, rows top to bottom.
    pub fn read_pixels(&self, context: &Context) -> Result<Vec<u8>, Error> {
        let Output::Offscreen { texture } = &self.output else {
            return Err(Error::InvalidArgument(
                "only offscreen targets can be read back".into(),
            ));
        };
        let row = self.width * 4;
        let padded =
            row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("read back"),
            size: u64::from(padded) * u64::from(self.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = context.device().create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        context.queue().submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        context.wait_idle()?;
        receiver
            .recv()
            .map_err(|e| Error::Gpu(e.to_string()))?
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|e| Error::Gpu(e.to_string()))?;
        let mut pixels = Vec::with_capacity((row * self.height) as usize);
        for line in mapped.chunks(padded as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        drop(mapped);
        buffer.unmap();
        Ok(pixels)
    }
}

fn pick_targets(context: &Context) -> PickTargets {
    let texture = |label, format| {
        context.device().create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    PickTargets {
        id: texture("pick ids", PICK_ID_FORMAT),
        point: texture("pick points", PICK_POINT_FORMAT),
        depth: texture("pick depth", DEPTH_FORMAT).create_view(&Default::default()),
        readback: context.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("pick read back"),
            size: 512,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        }),
        frame: FrameBinding::new(context),
    }
}

fn offscreen_texture(
    context: &Context,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> wgpu::Texture {
    context.device().create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn attachments(
    context: &Context,
    format: wgpu::TextureFormat,
    samples: u32,
    width: u32,
    height: u32,
) -> (Option<wgpu::TextureView>, wgpu::TextureView) {
    let texture = |label, format, samples| {
        context
            .device()
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default())
    };
    let multisampled = (samples > 1).then(|| texture("multisampled colour", format, samples));
    (multisampled, texture("depth", DEPTH_FORMAT, samples))
}
