// SPDX-License-Identifier: MPL-2.0
//! The G-code layer: a document's moves from the move buffer (`docs/spec.md`, "The G-code
//! move buffer"), 28 bytes a move, uploaded once. Each move is one instance of a 10-vertex
//! bead expanded in the vertex stage; scrubbing changes only the first move and the instance
//! count, and recolouring one uniform.

pub mod bounds;
pub mod rules;

use std::fmt;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::layer::{
    Bounds, FrameState, Layer, PipelineCache, TargetFormat, depth_state, shader_module,
};
use crate::{Context, Error};

/// The WGSL of the layer's pipelines, after the frame block.
pub const GCODE_WGSL: &str = include_str!("../../../shaders/gcode.wgsl");

/// What a colouring is called in [`GCodeState::coloring`] (`VKR_GCODE_COLORING_*`).
pub mod coloring {
    pub const FEATURE: u32 = 0;
    pub const SPEED: u32 = 1;
    pub const FAN: u32 = 2;
    pub const HEIGHT: u32 = 3;
    pub const WIDTH: u32 = 4;
    pub const FLOW: u32 = 5;
    pub const TOOL: u32 = 6;
}

/// Move kinds in [`Segment::info`] bits 0–7. Every other kind draws nothing.
pub mod kind {
    pub const TRAVEL: u8 = 0;
    pub const EXTRUSION: u8 = 1;
}

/// One move's 16 bytes beside its 12-byte end point (`VKRGCodeSegment`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Segment {
    pub width: f32,
    pub height: f32,
    /// Millimetres per second.
    pub speed: f32,
    /// Kind (bits 0–7), line type (8–15), tool (16–23), fan 0–255 (24–31).
    pub info: u32,
}

impl Segment {
    pub fn new(
        kind: u8,
        feature: u8,
        tool: u8,
        fan: u8,
        width: f32,
        height: f32,
        speed: f32,
    ) -> Segment {
        Segment {
            width,
            height,
            speed,
            info: u32::from(kind)
                | (u32::from(feature) << 8)
                | (u32::from(tool) << 16)
                | (u32::from(fan) << 24),
        }
    }
}

/// Colours in linear sRGB and which line types show; the shader's uniform block byte for
/// byte (`VKRGCodePalette`), so it's uploaded as is.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Palette {
    /// By line type.
    pub features: [[f32; 4]; 256],
    /// Five stops for the numeric colourings.
    pub gradient: [[f32; 4]; 5],
    pub tools: [[f32; 4]; 16],
    pub travel: [f32; 4],
    pub marker: [f32; 4],
    /// The bed grid, already blended over the background.
    pub bed: [f32; 4],
    /// What the host clears to (`VKRFrame::background`); the layer itself doesn't read it.
    pub background: [f32; 4],
    /// Nonzero where the line type shows.
    pub visible: [u8; 256],
}

impl Default for Palette {
    fn default() -> Palette {
        let white = [1.0, 1.0, 1.0, 1.0];
        Palette {
            features: [white; 256],
            gradient: [white; 5],
            tools: [white; 16],
            travel: [0.2, 0.4, 1.0, 1.0],
            marker: white,
            bed: [0.3, 0.3, 0.3, 1.0],
            background: [0.1, 0.1, 0.11, 1.0],
            visible: [1; 256],
        }
    }
}

impl fmt::Debug for Palette {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Palette")
            .field("background", &self.background)
            .finish_non_exhaustive()
    }
}

/// Which moves show, and how (`VKRGCodeState`). The camera comes from the frame.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GCodeState {
    /// The tool marker's tip (xyz) and height in millimetres (w); w ≤ 0 hides it.
    pub marker: [f32; 4],
    /// Moves `first_move ..< first_move + move_count` are drawn.
    pub first_move: u32,
    pub move_count: u32,
    /// [`coloring`].
    pub coloring: u32,
    /// Tools in use (1–16), for the tool colouring.
    pub tool_count: u32,
    /// The value range the gradient spans, for the numeric colourings.
    pub range_min: f32,
    pub range_max: f32,
    /// Nonzero draws travel moves as lines.
    pub show_travel: u32,
    pub reserved: u32,
}

impl Default for GCodeState {
    fn default() -> GCodeState {
        GCodeState {
            marker: [0.0; 4],
            first_move: 0,
            move_count: 0,
            coloring: coloring::FEATURE,
            tool_count: 1,
            range_min: 0.0,
            range_max: 1.0,
            show_travel: 0,
            reserved: 0,
        }
    }
}

/// The `GCode` uniform block in `gcode.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct GCodeUniforms {
    light: [f32; 4],
    marker: [f32; 4],
    first_move: u32,
    coloring: u32,
    tool_count: u32,
    pad0: u32,
    range_min: f32,
    range_max: f32,
    pad1: [f32; 2],
}

impl GCodeUniforms {
    fn new(state: &GCodeState, view: glam::Mat4) -> GCodeUniforms {
        // Above and behind the viewer, where GCodeKitUI's Metal renderer puts its light, so
        // the two renderers shade alike.
        let back = view.inverse().z_axis.truncate();
        let light = Vec3::new(back.x, back.y, back.z + 1.2).normalize();
        GCodeUniforms {
            light: light.extend(0.0).to_array(),
            marker: state.marker,
            first_move: state.first_move,
            coloring: state.coloring,
            tool_count: bounds::uploaded_tool_count(state.tool_count),
            pad0: 0,
            range_min: state.range_min,
            range_max: state.range_max,
            pad1: [0.0; 2],
        }
    }
}

const BEAD_INDEX_COUNT: u32 = 48;

struct Pipelines {
    bead: wgpu::RenderPipeline,
    marker: wgpu::RenderPipeline,
    travel: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
}

/// A document's moves, drawn as beads, travel lines, a tool marker and, if given, a bed grid.
pub struct GCodeLayer {
    move_count: u32,
    bounds: Option<Bounds>,
    points: wgpu::Buffer,
    segments: wgpu::Buffer,
    grid: Option<(wgpu::Buffer, u32)>,
    bead_indices: wgpu::Buffer,
    marker_mesh: wgpu::Buffer,
    marker_vertex_count: u32,
    uniforms: wgpu::Buffer,
    palette_buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    pipelines: PipelineCache<Pipelines>,
    state: GCodeState,
    palette: Box<Palette>,
    palette_written: bool,
}

impl fmt::Debug for GCodeLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GCodeLayer")
            .field("moves", &self.move_count)
            .field("gpu_bytes", &self.gpu_bytes())
            .finish_non_exhaustive()
    }
}

/// The most moves one layer can hold on this device.
pub fn max_moves(context: &Context) -> u64 {
    let limits = context.device().limits();
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    (binding / std::mem::size_of::<Segment>() as u64)
        .min(binding / 12 - 1)
        .min(bounds::MAX_MOVES)
}

impl GCodeLayer {
    /// Uploads a document's moves straight from the caller's memory (one copy, into GPU
    /// memory). `points` holds `segments.len() + 1` points as packed x, y, z; move `m` runs
    /// from point `m` to point `m + 1`. `grid` holds line-list vertices for a bed grid, packed
    /// the same way, and may be empty.
    pub fn new(
        context: &Context,
        points: &[f32],
        segments: &[Segment],
        grid: &[f32],
    ) -> Result<GCodeLayer, Error> {
        if !context
            .adapter()
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
        {
            return Err(Error::Unavailable(
                "the GPU can't read storage buffers in vertex shaders".into(),
            ));
        }
        bounds::check_scene(segments.len() as u64, max_moves(context))?;
        if points.len() != (segments.len() + 1) * 3 {
            return Err(Error::InvalidArgument(format!(
                "{} moves need {} point floats, not {}",
                segments.len(),
                (segments.len() + 1) * 3,
                points.len()
            )));
        }
        if !grid.len().is_multiple_of(6) {
            return Err(Error::InvalidArgument(
                "grid vertices come in pairs of three floats".into(),
            ));
        }
        let device = context.device();
        let uniform = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("G-code"),
            entries: &[uniform(0), uniform(1), storage(2), storage(3)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("G-code"),
            bind_group_layouts: &[Some(context.frame_layout()), Some(&layout)],
            immediate_size: 0,
        });
        // With wgpu's bounds checks on: turning them off measured no faster (SlicerKit SK-32),
        // and move buffers come from files of any origin. `bounds` keeps the CPU-side checks
        // that hold even without them.
        let module = shader_module(context, "gcode.wgsl", GCODE_WGSL);
        let palette = Box::<Palette>::default();
        let mesh = marker_mesh();
        let (
            points_buffer,
            segments_buffer,
            grid_buffer,
            bead_indices,
            marker_buffer,
            uniforms,
            palette_buffer,
        ) = context.checked(|| {
            let storage = wgpu::BufferUsages::STORAGE;
            let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
            (
                buffer_with(device, "points", bytemuck::cast_slice(points), storage),
                buffer_with(device, "segments", bytemuck::cast_slice(segments), storage),
                (!grid.is_empty()).then(|| {
                    buffer_with(
                        device,
                        "bed grid",
                        bytemuck::cast_slice(grid),
                        wgpu::BufferUsages::VERTEX,
                    )
                }),
                buffer_with(
                    device,
                    "bead indices",
                    bytemuck::cast_slice(&bead_indices()),
                    wgpu::BufferUsages::INDEX,
                ),
                buffer_with(
                    device,
                    "tool marker",
                    bytemuck::cast_slice(&mesh),
                    wgpu::BufferUsages::VERTEX,
                ),
                buffer_with(
                    device,
                    "G-code state",
                    bytemuck::bytes_of(&GCodeUniforms::zeroed()),
                    uniform,
                ),
                buffer_with(
                    device,
                    "G-code palette",
                    bytemuck::bytes_of(palette.as_ref()),
                    uniform,
                ),
            )
        })?;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("G-code"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: palette_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: points_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: segments_buffer.as_entire_binding(),
                },
            ],
        });
        Ok(GCodeLayer {
            move_count: segments.len() as u32,
            bounds: extrusion_bounds(points, segments),
            points: points_buffer,
            segments: segments_buffer,
            grid: grid_buffer.map(|buffer| (buffer, (grid.len() / 3) as u32)),
            bead_indices,
            marker_mesh: marker_buffer,
            marker_vertex_count: (mesh.len() / 2) as u32,
            uniforms,
            palette_buffer,
            group,
            pipeline_layout,
            module,
            pipelines: PipelineCache::default(),
            state: GCodeState::default(),
            palette,
            palette_written: true,
        })
    }

    pub fn move_count(&self) -> u32 {
        self.move_count
    }

    pub fn state(&self) -> &GCodeState {
        &self.state
    }

    /// Which moves show and how, and their colours. A range past the last move is refused
    /// and leaves the layer as it was.
    pub fn set(&mut self, state: &GCodeState, palette: &Palette) -> Result<(), Error> {
        bounds::check_draw(self.move_count, state.first_move, state.move_count)?;
        self.state = *state;
        if *self.palette != *palette {
            *self.palette = *palette;
            self.palette_written = false;
        }
        Ok(())
    }

    fn pipelines(&mut self, context: &Context, format: TargetFormat) -> &Pipelines {
        let (module, layout) = (&self.module, &self.pipeline_layout);
        self.pipelines.get_or_make(format, || {
            let make = |label: &str,
                        vertex: &str,
                        fragment: &str,
                        topology,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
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
                            topology,
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less)),
                        multisample: wgpu::MultisampleState {
                            count: format.samples,
                            ..Default::default()
                        },
                        fragment: Some(wgpu::FragmentState {
                            module,
                            entry_point: Some(fragment),
                            compilation_options: Default::default(),
                            targets: &[Some(wgpu::ColorTargetState {
                                format: format.color,
                                blend: None,
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                        }),
                        multiview_mask: None,
                        cache: None,
                    })
            };
            let marker_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
            let grid_attributes = wgpu::vertex_attr_array![0 => Float32x3];
            let marker_layout = wgpu::VertexBufferLayout {
                array_stride: 24,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &marker_attributes,
            };
            let grid_layout = wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &grid_attributes,
            };
            let triangles = wgpu::PrimitiveTopology::TriangleList;
            let lines = wgpu::PrimitiveTopology::LineList;
            Pipelines {
                bead: make(
                    "G-code beads",
                    "bead_vertex",
                    "shaded_fragment",
                    triangles,
                    &[],
                ),
                marker: make(
                    "tool marker",
                    "marker_vertex",
                    "shaded_fragment",
                    triangles,
                    &[Some(marker_layout)],
                ),
                travel: make("travel moves", "travel_vertex", "line_fragment", lines, &[]),
                grid: make(
                    "G-code bed grid",
                    "grid_vertex",
                    "line_fragment",
                    lines,
                    &[Some(grid_layout)],
                ),
            }
        })
    }
}

impl Layer for GCodeLayer {
    fn bounds(&self) -> Option<Bounds> {
        self.bounds
    }

    fn draw(&mut self, frame: &FrameState<'_>, pass: &mut wgpu::RenderPass<'_>) {
        let context = frame.context;
        let uniforms = GCodeUniforms::new(&self.state, frame.camera.view);
        context
            .queue()
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        if !self.palette_written {
            context.queue().write_buffer(
                &self.palette_buffer,
                0,
                bytemuck::bytes_of(self.palette.as_ref()),
            );
            self.palette_written = true;
        }
        let state = self.state;
        self.pipelines(context, frame.target);
        let pipelines = self
            .pipelines
            .get_or_make(frame.target, || unreachable!("made above"));
        pass.set_bind_group(1, &self.group, &[]);
        if let Some((grid, count)) = &self.grid {
            pass.set_pipeline(&pipelines.grid);
            pass.set_vertex_buffer(0, grid.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if state.move_count > 0 {
            pass.set_pipeline(&pipelines.bead);
            pass.set_index_buffer(self.bead_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..BEAD_INDEX_COUNT, 0, 0..state.move_count);
            if state.show_travel != 0 {
                pass.set_pipeline(&pipelines.travel);
                pass.draw(0..2, 0..state.move_count);
            }
        }
        if state.marker[3] > 0.0 {
            pass.set_pipeline(&pipelines.marker);
            pass.set_vertex_buffer(0, self.marker_mesh.slice(..));
            pass.draw(0..self.marker_vertex_count, 0..1);
        }
    }

    fn gpu_bytes(&self) -> u64 {
        self.points.size() + self.segments.size() + self.grid.as_ref().map_or(0, |(g, _)| g.size())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// The box around the extrusions, or around every point when nothing extrudes.
fn extrusion_bounds(points: &[f32], segments: &[Segment]) -> Option<Bounds> {
    let point = |i: usize| Vec3::new(points[3 * i], points[3 * i + 1], points[3 * i + 2]);
    let finite = |p: &Vec3| p.is_finite();
    let extruded = segments
        .iter()
        .enumerate()
        .filter(|(_, s)| (s.info & 0xff) as u8 == kind::EXTRUSION)
        .flat_map(|(m, _)| [point(m), point(m + 1)])
        .filter(finite)
        .fold(None, |b: Option<Bounds>, p| {
            Some(b.map_or(Bounds { min: p, max: p }, |b| {
                b.union(Bounds { min: p, max: p })
            }))
        });
    extruded.or_else(|| {
        (0..=segments.len())
            .map(point)
            .filter(finite)
            .fold(None, |b: Option<Bounds>, p| {
                Some(b.map_or(Bounds { min: p, max: p }, |b| {
                    b.union(Bounds { min: p, max: p })
                }))
            })
    })
}

fn buffer_with(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    let size =
        (contents.len() as u64).div_ceil(wgpu::COPY_BUFFER_ALIGNMENT) * wgpu::COPY_BUFFER_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(4),
        usage,
        mapped_at_creation: true,
    });
    buffer
        .slice(..)
        .get_mapped_range_mut()
        .expect("a buffer mapped at creation maps whole")
        .slice(..contents.len())
        .copy_from_slice(contents);
    buffer.unmap();
    buffer
}

/// The bead: ring 0–3 at the start (top, side, bottom, other side), ring 4–7 at the end,
/// tips 8 and 9 beyond each end. 48 indices.
fn bead_indices() -> Vec<u16> {
    let mut indices = Vec::with_capacity(BEAD_INDEX_COUNT as usize);
    for corner in 0..4u16 {
        let next = (corner + 1) % 4;
        indices.extend_from_slice(&[corner, next, 4 + next, corner, 4 + next, 4 + corner]);
        indices.extend_from_slice(&[8, next, corner, 9, 4 + corner, 4 + next]);
    }
    indices
}

/// The tool marker: a cone with its tip at the origin, one unit tall, as position and normal
/// pairs (triangle list).
fn marker_mesh() -> Vec<[f32; 3]> {
    let sides = 20;
    let radius = 0.35f32;
    let up = [0.0, 0.0, 1.0];
    let normalize = |v: [f32; 3]| Vec3::from_array(v).normalize().to_array();
    let mut mesh = Vec::with_capacity(sides * 12);
    for side in 0..sides {
        let a0 = side as f32 / sides as f32 * std::f32::consts::TAU;
        let a1 = (side + 1) as f32 / sides as f32 * std::f32::consts::TAU;
        let rim0 = [radius * a0.cos(), radius * a0.sin(), 1.0];
        let rim1 = [radius * a1.cos(), radius * a1.sin(), 1.0];
        let n0 = normalize([a0.cos(), a0.sin(), -radius]);
        let n1 = normalize([a1.cos(), a1.sin(), -radius]);
        let tip = normalize([n0[0] + n1[0], n0[1] + n1[1], n0[2] + n1[2]]);
        for (position, normal) in [
            ([0.0; 3], tip),
            (rim0, n0),
            (rim1, n1),
            (up, up),
            (rim1, up),
            (rim0, up),
        ] {
            mesh.push(position);
            mesh.push(normal);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_the_header_and_the_shader() {
        assert_eq!(std::mem::size_of::<Segment>(), 16);
        assert_eq!(std::mem::size_of::<Palette>(), 4752);
        assert_eq!(std::mem::offset_of!(Palette, gradient), 4096);
        assert_eq!(std::mem::offset_of!(Palette, tools), 4176);
        assert_eq!(std::mem::offset_of!(Palette, travel), 4432);
        assert_eq!(std::mem::offset_of!(Palette, visible), 4496);
        assert_eq!(std::mem::size_of::<GCodeUniforms>(), 64);
        assert_eq!(std::mem::size_of::<GCodeState>(), 48);
    }

    #[test]
    fn bead_and_marker_geometry() {
        let indices = bead_indices();
        assert_eq!(indices.len(), 48);
        assert!(indices.iter().all(|&i| i < 10));
        for vertex in 0..10 {
            assert!(indices.contains(&vertex), "vertex {vertex}");
        }
        assert_eq!(
            marker_mesh().len(),
            240,
            "20 sides, two triangles of position and normal pairs each"
        );
    }

    #[test]
    fn the_light_sits_above_and_behind_the_viewer() {
        // Camera at (0, -100, 0) looking toward +Y: back is -Y.
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, -100.0, 0.0), Vec3::ZERO, Vec3::Z);
        let uniforms = GCodeUniforms::new(
            &GCodeState {
                tool_count: 40,
                ..Default::default()
            },
            view,
        );
        let expected = Vec3::new(0.0, -1.0, 1.2).normalize();
        assert!((Vec3::from_slice(&uniforms.light[..3]) - expected).length() < 1e-5);
        assert_eq!(uniforms.tool_count, 16, "clamped to the palette's tools");
    }

    #[test]
    fn bounds_cover_the_extrusions_and_skip_start_travel() {
        let points = [0.0, 0.0, 0.0, 10.0, 10.0, 0.2, 30.0, 10.0, 0.2];
        let segments = [
            Segment::new(kind::TRAVEL, 0, 0, 0, 0.0, 0.0, 150.0),
            Segment::new(kind::EXTRUSION, 1, 0, 0, 0.4, 0.2, 30.0),
        ];
        let b = extrusion_bounds(&points, &segments).unwrap();
        assert_eq!(b.min, Vec3::new(10.0, 10.0, 0.2));
        assert_eq!(b.max, Vec3::new(30.0, 10.0, 0.2));
        let travel_only = [segments[0], segments[0]];
        assert_eq!(
            extrusion_bounds(&points, &travel_only).unwrap().min,
            Vec3::ZERO
        );
    }
}
