// SPDX-License-Identifier: MPL-2.0
//! Meshes placed on the plate: flat or smooth lighting, selection, hover, the outside-volume
//! tint, and picking.

use std::any::Any;

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use super::{OBJECTS_WGSL, ObjectSlots, ObjectUniforms};
use crate::layer::{
    Bounds, FrameState, Layer, PipelineCache, TargetFormat, depth_state, shader_module,
};
use crate::{Context, Error, PICK_ID_FORMAT, PICK_POINT_FORMAT};

const SOURCE: &str = include_str!("../../shaders/meshes.wgsl");
const POSITION_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![0 => Float32x3];
const NORMAL_ATTRIBUTES: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![1 => Float32x3];
const POSITIONS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &POSITION_ATTRIBUTES,
};
const NORMALS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 12,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &NORMAL_ATTRIBUTES,
};

/// One mesh's buffers: positions (12 bytes a vertex), optional normals, 32-bit indices.
struct Mesh {
    positions: wgpu::Buffer,
    normals: Option<wgpu::Buffer>,
    indices: wgpu::Buffer,
    index_count: u32,
    local_min: Vec3,
    local_max: Vec3,
}

/// The count for a draw: 32 bits, checked, not cut.
fn index_count(indices: usize) -> Result<u32, Error> {
    u32::try_from(indices).map_err(|_| {
        Error::TooLarge(format!(
            "the mesh has {indices} indices; 32-bit indices count at most {}",
            u32::MAX
        ))
    })
}

struct Object {
    mesh: Mesh,
    transform: Mat4,
    color: [f32; 4],
    flags: u32,
}

struct Pipelines {
    flat: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
}

/// Meshes, each placed by a matrix with a colour and [`crate::flags`]. Object ids start at 1.
pub struct MeshLayer {
    objects: Vec<Option<Object>>,
    slots: Option<ObjectSlots>,
    module: Option<wgpu::ShaderModule>,
    layout: Option<wgpu::PipelineLayout>,
    pipelines: PipelineCache<Pipelines>,
    pick: Option<wgpu::RenderPipeline>,
}

impl Default for MeshLayer {
    fn default() -> Self {
        MeshLayer::new()
    }
}

impl MeshLayer {
    pub fn new() -> MeshLayer {
        MeshLayer {
            objects: Vec::new(),
            slots: None,
            module: None,
            layout: None,
            pipelines: PipelineCache::default(),
            pick: None,
        }
    }

    /// Uploads a mesh and returns its object's id. `positions` and `normals` hold one vertex
    /// every `stride` floats (3, or 4 for Swift's `SIMD3<Float>`), read in place and packed
    /// to 12 bytes on the GPU. Without normals the mesh is shaded flat.
    pub fn add(
        &mut self,
        context: &Context,
        positions: &[f32],
        normals: Option<&[f32]>,
        stride: usize,
        indices: &[u32],
    ) -> Result<u32, Error> {
        if stride < 3 || !positions.len().is_multiple_of(stride) {
            return Err(Error::InvalidArgument(
                "positions must be whole vertices of at least three floats".into(),
            ));
        }
        let vertex_count = positions.len() / stride;
        if !indices.len().is_multiple_of(3) || indices.iter().any(|&i| i as usize >= vertex_count) {
            return Err(Error::InvalidArgument(
                "indices must be whole triangles of vertices that exist".into(),
            ));
        }
        if normals.is_some_and(|n| n.len() != positions.len()) {
            return Err(Error::InvalidArgument("one normal per vertex".into()));
        }
        // Checked before any buffer is made: wgpu panics on one over the device's limit.
        let index_count = index_count(indices.len())?;
        let limit = context.device().limits().max_buffer_size;
        let vertex_bytes = vertex_count as u64 * 12;
        let index_bytes = indices.len() as u64 * 4;
        for (what, bytes) in [("positions", vertex_bytes), ("indices", index_bytes)] {
            if bytes > limit {
                return Err(Error::TooLarge(format!(
                    "the mesh's {what} take {bytes} bytes, more than the GPU's largest buffer \
                     ({limit} bytes)"
                )));
            }
        }
        let pack = |values: &[f32]| -> Vec<f32> {
            if stride == 3 {
                return values.to_vec();
            }
            let mut packed = Vec::with_capacity(vertex_count * 3);
            for v in values.chunks_exact(stride) {
                packed.extend_from_slice(&v[..3]);
            }
            packed
        };
        let packed = pack(positions);
        let (mut local_min, mut local_max) =
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for p in packed.as_chunks::<3>().0 {
            let p = Vec3::new(p[0], p[1], p[2]);
            if p.is_finite() {
                local_min = local_min.min(p);
                local_max = local_max.max(p);
            }
        }
        let device = context.device();
        let mesh = context.checked(|| {
            let vertex = |label, data: &[f32]| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: bytemuck::cast_slice(data),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            };
            Mesh {
                positions: vertex("positions", &packed),
                normals: normals.map(|n| vertex("normals", &pack(n))),
                indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("indices"),
                    contents: bytemuck::cast_slice(indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count,
                local_min,
                local_max,
            }
        })?;
        self.objects.push(Some(Object {
            mesh,
            transform: Mat4::IDENTITY,
            color: [0.55, 0.62, 0.72, 1.0],
            flags: 0,
        }));
        Ok(self.objects.len() as u32)
    }

    pub fn remove(&mut self, id: u32) {
        if let Some(slot) = id
            .checked_sub(1)
            .and_then(|i| self.objects.get_mut(i as usize))
        {
            *slot = None;
        }
    }

    fn object(&self, id: u32) -> Option<&Object> {
        self.objects.get(id.checked_sub(1)? as usize)?.as_ref()
    }

    /// Places an object (column-major model matrix), colours it (linear RGBA) and sets its
    /// [`crate::flags`].
    pub fn set(
        &mut self,
        id: u32,
        transform: &[f32; 16],
        color: [f32; 4],
        flags: u32,
    ) -> Result<(), Error> {
        let object = id
            .checked_sub(1)
            .and_then(|i| self.objects.get_mut(i as usize))
            .and_then(Option::as_mut)
            .ok_or_else(|| Error::InvalidArgument(format!("no object {id}")))?;
        object.transform = Mat4::from_cols_array(transform);
        object.color = color;
        object.flags = flags;
        Ok(())
    }

    /// Whether any corner of an object's box, as placed, lies outside `volume`. The box is
    /// the mesh's own, so a turned object can be reported outside a little early.
    pub fn is_outside(&self, id: u32, volume: Bounds) -> bool {
        let Some(object) = self.object(id) else {
            return false;
        };
        let (a, b) = (object.mesh.local_min, object.mesh.local_max);
        (0..8).any(|k| {
            let corner = Vec3::new(
                if k & 1 == 0 { a.x } else { b.x },
                if k & 2 == 0 { a.y } else { b.y },
                if k & 4 == 0 { a.z } else { b.z },
            );
            let p = object.transform.transform_point3(corner);
            p.cmplt(volume.min - 0.01).any() || p.cmpgt(volume.max + 0.01).any()
        })
    }

    fn visible(&self) -> impl Iterator<Item = (usize, &Object)> {
        self.objects.iter().enumerate().filter_map(|(i, o)| {
            o.as_ref()
                .filter(|o| o.flags & crate::flags::HIDDEN == 0)
                .map(|o| (i, o))
        })
    }

    fn upload(&mut self, frame: &FrameState<'_>) {
        let context = frame.context;
        let slots = self.slots.get_or_insert_with(|| ObjectSlots::new(context));
        let base = frame.pick_base;
        let uniforms = self.objects.iter().enumerate().filter_map(|(i, o)| {
            o.as_ref().map(|o| {
                (
                    i,
                    ObjectUniforms::new(o.transform, o.color, o.flags, base | (i as u32 + 1)),
                )
            })
        });
        slots.upload(context, uniforms);
    }

    /// The shader and pipeline layout, made once.
    fn shader(&mut self, context: &Context) -> (wgpu::ShaderModule, wgpu::PipelineLayout) {
        let slots = self
            .slots
            .as_ref()
            .expect("uploaded before pipelines are made");
        let layout = self.layout.get_or_insert_with(|| {
            context
                .device()
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("meshes"),
                    bind_group_layouts: &[Some(context.frame_layout()), Some(&slots.layout)],
                    immediate_size: 0,
                })
        });
        let module = self.module.get_or_insert_with(|| {
            shader_module(context, "meshes", &format!("{OBJECTS_WGSL}\n{SOURCE}"))
        });
        (module.clone(), layout.clone())
    }

    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: Option<&Pipelines>,
        pick: Option<&wgpu::RenderPipeline>,
    ) {
        let slots = self.slots.as_ref().expect("uploaded before drawing");
        for (i, o) in self.visible() {
            pass.set_bind_group(1, &slots.group, &[ObjectSlots::offset(i)]);
            pass.set_vertex_buffer(0, o.mesh.positions.slice(..));
            match (pipelines, pick, &o.mesh.normals) {
                (Some(p), _, Some(normals)) => {
                    pass.set_pipeline(&p.smooth);
                    pass.set_vertex_buffer(1, normals.slice(..));
                }
                (Some(p), _, None) => pass.set_pipeline(&p.flat),
                (None, Some(pick), _) => pass.set_pipeline(pick),
                (None, None, _) => return,
            }
            pass.set_index_buffer(o.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..o.mesh.index_count, 0, 0..1);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    context: &Context,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    label: &str,
    (vertex, fragment): (&str, &str),
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    targets: &[Option<wgpu::ColorTargetState>],
    samples: u32,
) -> wgpu::RenderPipeline {
    context
        .device()
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets,
            }),
            multiview_mask: None,
            cache: None,
        })
}

impl Layer for MeshLayer {
    fn bounds(&self) -> Option<Bounds> {
        self.objects
            .iter()
            .flatten()
            .filter(|o| o.mesh.local_min.is_finite())
            .map(|o| {
                let (a, b) = (o.mesh.local_min, o.mesh.local_max);
                let corners = (0..8).map(|k| {
                    o.transform.transform_point3(Vec3::new(
                        if k & 1 == 0 { a.x } else { b.x },
                        if k & 2 == 0 { a.y } else { b.y },
                        if k & 4 == 0 { a.z } else { b.z },
                    ))
                });
                corners.fold(
                    Bounds {
                        min: Vec3::INFINITY,
                        max: Vec3::NEG_INFINITY,
                    },
                    |acc, p| Bounds {
                        min: acc.min.min(p),
                        max: acc.max.max(p),
                    },
                )
            })
            .reduce(Bounds::union)
    }

    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        if self.objects.iter().all(Option::is_none) {
            return;
        }
        self.upload(frame);
        let context = frame.context;
        let (module, layout) = self.shader(context);
        let TargetFormat { color, samples } = frame.target;
        let target = [Some(wgpu::ColorTargetState {
            format: color,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipelines = self.pipelines.get_or_make(frame.target, || Pipelines {
            flat: pipeline(
                context,
                &layout,
                &module,
                "flat meshes",
                ("flat_vertex", "flat_fragment"),
                &[Some(POSITIONS)],
                &target,
                samples,
            ),
            smooth: pipeline(
                context,
                &layout,
                &module,
                "smooth meshes",
                ("smooth_vertex", "smooth_fragment"),
                &[Some(POSITIONS), Some(NORMALS)],
                &target,
                samples,
            ),
        });
        // Pipelines are reference-counted handles: clone them so `record` can borrow self.
        let pipelines = Pipelines {
            flat: pipelines.flat.clone(),
            smooth: pipelines.smooth.clone(),
        };
        self.record(pass, Some(&pipelines), None);
    }

    fn draw_ids(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        if self.objects.iter().all(Option::is_none) {
            return;
        }
        self.upload(frame);
        let context = frame.context;
        let (module, layout) = self.shader(context);
        let pick = self
            .pick
            .get_or_insert_with(|| {
                let targets = [
                    Some(wgpu::ColorTargetState {
                        format: PICK_ID_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: PICK_POINT_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ];
                pipeline(
                    context,
                    &layout,
                    &module,
                    "pick meshes",
                    ("flat_vertex", "pick_fragment"),
                    &[Some(POSITIONS)],
                    &targets,
                    1,
                )
            })
            .clone();
        self.record(pass, None, Some(&pick));
    }

    fn gpu_bytes(&self) -> u64 {
        self.objects
            .iter()
            .flatten()
            .map(|o| {
                o.mesh.positions.size()
                    + o.mesh.indices.size()
                    + o.mesh.normals.as_ref().map_or(0, |n| n.size())
            })
            .sum()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A context whose largest buffer is 4 KiB, or `None` without a GPU.
    fn small_context() -> Option<Context> {
        pollster::block_on(Context::with_limits(|l| l.max_buffer_size = 4096))
            .inspect_err(|e| eprintln!("no GPU, skipped: {e}"))
            .ok()
    }

    /// A strip of `n` triangles over `n + 2` vertices, three floats each.
    fn strip(n: usize) -> (Vec<f32>, Vec<u32>) {
        let positions = (0..n + 2)
            .flat_map(|i| [i as f32, (i % 2) as f32, 0.0])
            .collect();
        let indices = (0..n as u32).flat_map(|i| [i, i + 1, i + 2]).collect();
        (positions, indices)
    }

    /// Why the sizes are checked before any buffer is made: wgpu's `create_buffer_init`
    /// panics on a buffer over the device's limit (h3ckman/sampo-3d#75), as the mesh layer used to.
    #[test]
    fn wgpu_panics_on_a_buffer_over_the_limit() {
        use wgpu::util::DeviceExt;
        let Some(context) = small_context() else {
            return;
        };
        // 402 vertices are 4824 bytes.
        let (positions, _) = strip(400);
        // Inside an error scope, as the old upload was: the error is captured, and then
        // `create_buffer_init` panics mapping the buffer that wasn't made.
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            context.checked(|| {
                context
                    .device()
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: None,
                        contents: bytemuck::cast_slice(&positions),
                        usage: wgpu::BufferUsages::VERTEX,
                    })
            })
        }));
        assert!(made.is_err(), "wgpu made a buffer over its limit");
    }

    #[test]
    fn a_mesh_over_the_largest_buffer_fails_with_its_size_and_the_limit() {
        let Some(context) = small_context() else {
            return;
        };
        // 342 vertices are 4104 bytes of positions; 300 triangles are 3600 bytes of indices.
        let (positions, indices) = strip(340);
        let mut layer = MeshLayer::new();
        let error = layer.add(&context, &positions, None, 3, &indices).err();
        assert!(
            matches!(&error, Some(Error::TooLarge(m)) if m.contains("positions take 4104 bytes")
                && m.contains("(4096 bytes)")),
            "{error:?}"
        );
        let (positions, indices) = strip(300);
        assert_eq!(
            layer.add(&context, &positions, None, 3, &indices).unwrap(),
            1
        );
        assert_eq!(layer.gpu_bytes(), 302 * 12 + 300 * 12);
    }

    #[test]
    fn index_counts_are_checked_not_cut() {
        assert_eq!(index_count(3).unwrap(), 3);
        assert_eq!(index_count(u32::MAX as usize).unwrap(), u32::MAX);
        let error = index_count(u32::MAX as usize + 1).unwrap_err();
        assert_eq!(
            error.to_string(),
            "too large: the mesh has 4294967296 indices; 32-bit indices count at most 4294967295"
        );
    }
}
