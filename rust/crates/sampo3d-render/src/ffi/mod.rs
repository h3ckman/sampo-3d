// SPDX-License-Identifier: MPL-2.0
//! The C ABI. cbindgen writes `include/sampo3d_render.h` from this module
//! (`scripts/render-header.sh`); Swift calls it directly, Kotlin through JNI.
//!
//! Objects: `VKRContext` (the GPU, one per process), `VKRScene` (layers: the bed, meshes,
//! handles, G-code), `VKRTarget` (a `CAMetalLayer` or an offscreen texture). Use a scene and
//! a target from one thread at a time. Calls that can fail return `VKR_OK` or a `VKR_ERR_*`
//! code, with a message from `vkr_last_error` on the same thread; panics are caught and
//! reported as `VKR_ERR_INTERNAL`. Matrices are column-major; positions are millimetres with
//! Z up; colours are linear RGBA.

use std::cell::RefCell;
#[cfg(target_vendor = "apple")]
use std::ffi::c_void;
use std::ffi::{CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::layers::PreparedMesh;
use crate::{
    BedStyle, Context, Error, FrameInput, HandleShape, Pick, ProcessMemoryLimit, Scene, Target,
};

pub mod facts;
pub mod gcode;
pub mod memory;

pub const VKR_OK: i32 = 0;
/// No GPU, or one without what the renderer needs.
pub const VKR_ERR_UNAVAILABLE: i32 = 1;
pub const VKR_ERR_INVALID_ARGUMENT: i32 = 2;
pub const VKR_ERR_OUT_OF_MEMORY: i32 = 3;
pub const VKR_ERR_SURFACE_LOST: i32 = 4;
pub const VKR_ERR_GPU: i32 = 5;
pub const VKR_ERR_INTERNAL: i32 = 6;
/// Bigger than the GPU or the format holds, such as a mesh over the device's largest buffer;
/// the message names the size and the limit.
pub const VKR_ERR_TOO_LARGE: i32 = 7;

/// Mesh object flags.
pub const VKR_FLAG_SELECTED: u32 = 1;
pub const VKR_FLAG_HOVERED: u32 = 2;
pub const VKR_FLAG_HIDDEN: u32 = 4;

/// Handle shapes: an arrow along +X from -0.5 to 0.5, a ring of radius 1 in the XY plane, a
/// sphere of radius 0.5; a cylinder along +X from -0.5 to 0.5 of radius 0.5, a cone along +X
/// (base of radius 0.5 at -0.5, tip at 0.5), a cube from -0.5 to 0.5, and a torus of radius 1
/// about +Z with a tube of radius 0.035.
pub const VKR_HANDLE_ARROW: u32 = 0;
pub const VKR_HANDLE_RING: u32 = 1;
pub const VKR_HANDLE_SPHERE: u32 = 2;
pub const VKR_HANDLE_CYLINDER: u32 = 3;
pub const VKR_HANDLE_CONE: u32 = 4;
pub const VKR_HANDLE_CUBE: u32 = 5;
pub const VKR_HANDLE_TORUS: u32 = 6;

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
}

pub(crate) fn fail(code: i32, message: String) -> i32 {
    LAST_ERROR
        .with(|e| *e.borrow_mut() = CString::new(message.replace('\0', " ")).unwrap_or_default());
    code
}

fn code(error: Error) -> i32 {
    let code = match &error {
        Error::Unavailable(_) => VKR_ERR_UNAVAILABLE,
        Error::InvalidArgument(_) => VKR_ERR_INVALID_ARGUMENT,
        Error::OutOfMemory(_) => VKR_ERR_OUT_OF_MEMORY,
        Error::SurfaceLost(_) => VKR_ERR_SURFACE_LOST,
        Error::Gpu(_) => VKR_ERR_GPU,
        Error::TooLarge(_) => VKR_ERR_TOO_LARGE,
    };
    fail(code, error.to_string())
}

/// Runs an ABI call: errors become codes, panics `VKR_ERR_INTERNAL`.
pub(crate) fn guarded(body: impl FnOnce() -> Result<(), Error>) -> i32 {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => VKR_OK,
        Ok(Err(error)) => code(error),
        Err(_) => fail(VKR_ERR_INTERNAL, "the renderer panicked".into()),
    }
}

pub(crate) fn invalid(what: &str) -> Error {
    Error::InvalidArgument(what.into())
}

/// The message for the last error on this thread.
#[unsafe(no_mangle)]
pub extern "C" fn vkr_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

/// Finds a GPU and sets it up. Slow (tens of milliseconds): once, off the main thread.
///
/// `process_memory_limit_bytes` points at the app's memory limit in bytes, as the host
/// measured it at launch (on iOS, `os_proc_available_memory()` plus the process's
/// `phys_footprint`), or is NULL for none (the Mac). It caps the GPU memory budget at the
/// smaller of it and Metal's `recommendedMaxWorkingSetSize`; GPU creations past 90 % of the cap
/// fail with `VKR_ERR_OUT_OF_MEMORY` (`sampo3d_render::memory`). A limit of 0, or a limit on a
/// backend other than Metal, is `VKR_ERR_INVALID_ARGUMENT`.
///
/// # Safety
/// `out` is a valid pointer; `process_memory_limit_bytes` is NULL or a valid pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_create(
    process_memory_limit_bytes: *const u64,
    out: *mut *mut Context,
) -> i32 {
    guarded(|| {
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        let process_limit = match unsafe { process_memory_limit_bytes.as_ref() } {
            None => None,
            Some(&bytes) => Some(
                ProcessMemoryLimit::from_bytes(bytes)
                    .ok_or_else(|| invalid("a process memory limit of 0 bytes"))?,
            ),
        };
        *out = Box::into_raw(Box::new(Context::new_blocking(process_limit)?));
        Ok(())
    })
}

/// # Safety
/// `context` came from `vkr_context_create` and nothing made from it remains.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_destroy(context: *mut Context) {
    if !context.is_null() {
        drop(unsafe { Box::from_raw(context) });
    }
}

/// The GPU and API, such as "Apple M3 Max (Metal)": writes at most `capacity` bytes with the
/// NUL and returns the full length.
///
/// # Safety
/// `buffer` holds `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_describe(
    context: *const Context,
    buffer: *mut c_char,
    capacity: usize,
) -> usize {
    let Some(context) = (unsafe { context.as_ref() }) else {
        return 0;
    };
    let text = context.adapter_description();
    if !buffer.is_null() && capacity > 0 {
        let n = text.len().min(capacity - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(text.as_ptr(), buffer.cast::<u8>(), n);
            *buffer.add(n) = 0;
        }
    }
    text.len()
}

/// The context's Metal device, an `id<MTLDevice>`, unretained and alive as long as the context;
/// NULL where the backend isn't Metal. A host sets its Core ML model's `preferredMetalDevice` to
/// it, so the model's outputs are on the device the renderer and photo to 3D's decoder use
/// (h3ckman/sampo-3d#94).
///
/// # Safety
/// `context` came from `vkr_context_create`.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_metal_device(context: *const Context) -> *const c_void {
    let Some(context) = (unsafe { context.as_ref() }) else {
        return std::ptr::null();
    };
    // SAFETY: the guard is only read, for the device's handle; the wgpu device holds a retain on
    // that MTLDevice for as long as the context lives.
    match unsafe { context.device().as_hal::<wgpu::hal::api::Metal>() } {
        Some(hal) => objc2::rc::Retained::as_ptr(hal.raw_device()).cast(),
        None => std::ptr::null(),
    }
}

/// # Safety
/// `context` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_context_wait_idle(context: *const Context) -> i32 {
    guarded(|| {
        unsafe { context.as_ref() }
            .ok_or_else(|| invalid("no context"))?
            .wait_idle()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vkr_scene_create() -> *mut Scene {
    Box::into_raw(Box::new(Scene::new()))
}

/// # Safety
/// `scene` came from `vkr_scene_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_destroy(scene: *mut Scene) {
    if !scene.is_null() {
        drop(unsafe { Box::from_raw(scene) });
    }
}

/// Removes a layer (one `vkr_scene_add_*_layer` returned, or the mesh layer's id).
///
/// # Safety
/// `scene` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_remove_layer(scene: *mut Scene, layer: u32) {
    if let Some(scene) = unsafe { scene.as_mut() } {
        scene.remove_layer(layer);
    }
}

/// Adds a mesh to the scene's mesh layer and returns its object id: `vkr_mesh_prepare` and
/// `vkr_scene_add_prepared_mesh` in one call, on the scene's thread.
///
/// # Safety
/// As `vkr_mesh_prepare`; `scene` and `out_id` are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_add_mesh(
    context: *const Context,
    scene: *mut Scene,
    positions: *const f32,
    normals: *const f32,
    vertex_count: usize,
    stride: usize,
    indices: *const u32,
    index_count: usize,
    out_id: *mut u32,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let out_id = unsafe { out_id.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        // SAFETY: the caller's arrays, as `vkr_mesh_prepare` requires.
        let mesh = unsafe {
            prepare(
                context,
                positions,
                normals,
                vertex_count,
                stride,
                indices,
                index_count,
            )
        }?;
        *out_id = scene.meshes().add_prepared(&mesh);
        Ok(())
    })
}

/// A prepared mesh from the caller's arrays.
///
/// # Safety
/// The arrays hold what the counts say, or are null.
unsafe fn prepare(
    context: &Context,
    positions: *const f32,
    normals: *const f32,
    vertex_count: usize,
    stride: usize,
    indices: *const u32,
    index_count: usize,
) -> Result<PreparedMesh, Error> {
    if positions.is_null() || indices.is_null() || vertex_count == 0 || index_count == 0 {
        return Err(invalid("a mesh needs positions and indices"));
    }
    let floats = vertex_count
        .checked_mul(stride)
        .ok_or_else(|| invalid("too many vertices"))?;
    // SAFETY: the caller promises `floats` floats at `positions` (and `normals` when not null)
    // and `index_count` indices at `indices`.
    let (positions, normals, indices) = unsafe {
        (
            std::slice::from_raw_parts(positions, floats),
            (!normals.is_null()).then(|| std::slice::from_raw_parts(normals, floats)),
            std::slice::from_raw_parts(indices, index_count),
        )
    };
    PreparedMesh::new(context, positions, normals, stride, indices)
}

/// Copies a mesh to the GPU without a scene, on any thread: the slow part of adding a mesh
/// (checking the arrays, packing them, the GPU's copy), so a caller can keep it off the
/// thread that draws. `positions` (and `normals`, or null for flat shading) hold `vertex_count`
/// vertices every `stride` floats (3, or 4 for `SIMD3<Float>`), packed straight into GPU
/// memory. A mesh over the device's largest buffer, or of more indices than 32 bits count,
/// fails with `VKR_ERR_TOO_LARGE`. Free it with `vkr_mesh_destroy`; objects made from it keep
/// its buffers.
///
/// # Safety
/// The arrays hold what the counts say; `out` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_mesh_prepare(
    context: *const Context,
    positions: *const f32,
    normals: *const f32,
    vertex_count: usize,
    stride: usize,
    indices: *const u32,
    index_count: usize,
    out: *mut *mut PreparedMesh,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        // SAFETY: the caller's arrays, as this function's contract says.
        let mesh = unsafe {
            prepare(
                context,
                positions,
                normals,
                vertex_count,
                stride,
                indices,
                index_count,
            )
        }?;
        *out = Box::into_raw(Box::new(mesh));
        Ok(())
    })
}

/// Bytes a prepared mesh holds on the GPU.
///
/// # Safety
/// `mesh` came from `vkr_mesh_prepare`, or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_mesh_gpu_bytes(mesh: *const PreparedMesh) -> u64 {
    unsafe { mesh.as_ref() }.map_or(0, PreparedMesh::gpu_bytes)
}

/// Frees a prepared mesh; objects added from it keep its buffers.
///
/// # Safety
/// `mesh` came from `vkr_mesh_prepare` and isn't used again, or is null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_mesh_destroy(mesh: *mut PreparedMesh) {
    if !mesh.is_null() {
        drop(unsafe { Box::from_raw(mesh) });
    }
}

/// Adds a prepared mesh to the scene's mesh layer and returns its object id. Cheap: the
/// object shares the mesh's GPU buffers, and nothing is copied. The mesh stays the caller's.
///
/// # Safety
/// `scene`, `mesh` and `out_id` are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_add_prepared_mesh(
    scene: *mut Scene,
    mesh: *const PreparedMesh,
    out_id: *mut u32,
) -> i32 {
    guarded(|| {
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let mesh = unsafe { mesh.as_ref() }.ok_or_else(|| invalid("no mesh"))?;
        let out_id = unsafe { out_id.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        *out_id = scene.meshes().add_prepared(mesh);
        Ok(())
    })
}

/// The mesh layer's id (what `VKRPick.layer` says for a mesh), or 0 before the first mesh.
///
/// # Safety
/// `scene` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_mesh_layer(scene: *const Scene) -> u32 {
    unsafe { scene.as_ref() }
        .and_then(Scene::meshes_id)
        .unwrap_or(0)
}

/// # Safety
/// `scene` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_remove_mesh(scene: *mut Scene, id: u32) {
    if let Some(scene) = unsafe { scene.as_mut() } {
        scene.meshes().remove(id);
    }
}

/// Places a mesh object, colours it and sets its `VKR_FLAG_*`.
///
/// # Safety
/// `transform` holds 16 floats and `color` 4.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_set_mesh(
    scene: *mut Scene,
    id: u32,
    transform: *const f32,
    color: *const f32,
    flags: u32,
) -> i32 {
    guarded(|| {
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let transform = unsafe { transform.cast::<[f32; 16]>().as_ref() }
            .ok_or_else(|| invalid("no transform"))?;
        let color =
            unsafe { color.cast::<[f32; 4]>().as_ref() }.ok_or_else(|| invalid("no colour"))?;
        scene.meshes().set(id, transform, *color, flags)
    })
}

/// Whether a mesh object's placed box reaches outside the build volume.
///
/// # Safety
/// `scene` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_is_outside_volume(scene: *const Scene, id: u32) -> bool {
    unsafe { scene.as_ref() }.is_some_and(|s| s.is_outside_volume(id))
}

/// A plate `x` by `y` mm from the origin, a grid every `grid_step` mm, and a build volume
/// `z` tall (0: none). A zero `x` or `y` removes the bed.
///
/// # Safety
/// `context` and `scene` are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_set_bed(
    context: *const Context,
    scene: *mut Scene,
    x: f32,
    y: f32,
    z: f32,
    grid_step: f32,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        scene.set_bed(context, [x, y, z], grid_step)
    })
}

/// The bed's colours, linear RGBA, and how often a grid line is a major one.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkrBedStyle {
    pub plate: [f32; 4],
    pub minor: [f32; 4],
    pub major: [f32; 4],
    /// The build volume's edges.
    pub volume: [f32; 4],
    /// Every `major_every`-th grid line from the origin is a major line; 0 makes none major.
    pub major_every: u32,
}

/// The default bed colours.
///
/// # Safety
/// `style` is valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_bed_style_init(style: *mut VkrBedStyle) {
    if let Some(style) = unsafe { style.as_mut() } {
        let d = BedStyle::default();
        *style = VkrBedStyle {
            plate: d.plate,
            minor: d.minor,
            major: d.major,
            volume: d.volume,
            major_every: d.major_every,
        };
    }
}

/// `vkr_scene_set_bed` in the given colours (null: the defaults).
///
/// # Safety
/// `context` and `scene` are valid; `style` is valid or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_set_bed_styled(
    context: *const Context,
    scene: *mut Scene,
    x: f32,
    y: f32,
    z: f32,
    grid_step: f32,
    style: *const VkrBedStyle,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let style = unsafe { style.as_ref() }.map_or_else(BedStyle::default, |s| BedStyle {
            plate: s.plate,
            minor: s.minor,
            major: s.major,
            volume: s.volume,
            major_every: s.major_every,
        });
        scene.set_bed_styled(context, [x, y, z], grid_step, &style)
    })
}

/// Translucent triangles over the scene, replacing the last ones: `vertices` holds
/// `vertex_count` vertices of 7 floats (x, y, z in millimetres; r, g, b, a linear with
/// straight alpha), three a triangle. Hidden behind opaque things, they write no depth.
///
/// # Safety
/// `vertices` holds `vertex_count * 7` floats (or is null with a count of 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_set_highlights(
    context: *const Context,
    scene: *mut Scene,
    vertices: *const f32,
    vertex_count: usize,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let vertices: &[[f32; 7]] = if vertex_count == 0 {
            &[]
        } else if vertices.is_null() {
            return Err(invalid("no highlight vertices"));
        } else {
            unsafe { std::slice::from_raw_parts(vertices.cast::<[f32; 7]>(), vertex_count) }
        };
        scene.highlights(context).set(context, vertices)
    })
}

/// One handle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkrHandle {
    /// `VKR_HANDLE_*`.
    pub shape: u32,
    pub transform: [f32; 16],
    pub color: [f32; 4],
}

/// The handles to draw this frame, over everything.
///
/// # Safety
/// `handles` holds `count` handles (or is null with a count of 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_set_handles(
    context: *const Context,
    scene: *mut Scene,
    handles: *const VkrHandle,
    count: usize,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let handles = if count == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(handles, count) }
        };
        let mut list = Vec::with_capacity(handles.len());
        for h in handles {
            let shape = match h.shape {
                VKR_HANDLE_ARROW => HandleShape::Arrow,
                VKR_HANDLE_RING => HandleShape::Ring,
                VKR_HANDLE_SPHERE => HandleShape::Sphere,
                VKR_HANDLE_CYLINDER => HandleShape::Cylinder,
                VKR_HANDLE_CONE => HandleShape::Cone,
                VKR_HANDLE_CUBE => HandleShape::Cube,
                VKR_HANDLE_TORUS => HandleShape::Torus,
                other => return Err(Error::InvalidArgument(format!("no handle shape {other}"))),
            };
            list.push((shape, h.transform, h.color));
        }
        scene.handles(context).set(&list);
        Ok(())
    })
}

/// Bytes the scene's layers hold on the GPU.
///
/// # Safety
/// `scene` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_scene_gpu_bytes(scene: *const Scene) -> u64 {
    unsafe { scene.as_ref() }.map_or(0, Scene::gpu_bytes)
}

/// A target drawing into a `CAMetalLayer`. Sizes in pixels.
///
/// # Safety
/// `layer` is a `CAMetalLayer` that outlives the target; `out` is valid.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_create_metal_layer(
    context: *const Context,
    layer: *mut c_void,
    width: u32,
    height: u32,
    out: *mut *mut Target,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        *out = Box::into_raw(Box::new(unsafe {
            Target::from_metal_layer(context, layer, width, height)
        }?));
        Ok(())
    })
}

/// A target drawing into a texture `vkr_target_read_pixels` reads back.
///
/// # Safety
/// `out` is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_create_offscreen(
    context: *const Context,
    width: u32,
    height: u32,
    out: *mut *mut Target,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        *out = Box::into_raw(Box::new(Target::offscreen(context, width, height)?));
        Ok(())
    })
}

/// Follows the drawable's size in pixels.
///
/// # Safety
/// `context` and `target` are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_resize(
    context: *const Context,
    target: *mut Target,
    width: u32,
    height: u32,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        unsafe { target.as_mut() }
            .ok_or_else(|| invalid("no target"))?
            .resize(context, width, height)
    })
}

/// Draws one frame of every layer and, for a surface, presents it.
///
/// # Safety
/// Every pointer is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_draw(
    context: *const Context,
    target: *mut Target,
    scene: *mut Scene,
    frame: *const FrameInput,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let target = unsafe { target.as_mut() }.ok_or_else(|| invalid("no target"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let frame = unsafe { frame.as_ref() }.ok_or_else(|| invalid("no frame"))?;
        target.draw(context, scene, frame)
    })
}

/// What's under pixel (`x`, `y`), origin top-left; `found` says whether anything is.
///
/// # Safety
/// Every pointer is valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_pick(
    context: *const Context,
    target: *mut Target,
    scene: *mut Scene,
    frame: *const FrameInput,
    x: f32,
    y: f32,
    out: *mut Pick,
    found: *mut bool,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let target = unsafe { target.as_mut() }.ok_or_else(|| invalid("no target"))?;
        let scene = unsafe { scene.as_mut() }.ok_or_else(|| invalid("no scene"))?;
        let frame = unsafe { frame.as_ref() }.ok_or_else(|| invalid("no frame"))?;
        let out = unsafe { out.as_mut() }.ok_or_else(|| invalid("no out pointer"))?;
        let found = unsafe { found.as_mut() }.ok_or_else(|| invalid("no found pointer"))?;
        let pick = target.pick(context, scene, frame, x, y)?;
        *found = pick.is_some();
        if let Some(pick) = pick {
            *out = pick;
        }
        Ok(())
    })
}

/// An offscreen target's pixels: RGBA8, sRGB, rows top to bottom, width × height × 4 bytes.
///
/// # Safety
/// `pixels` holds `capacity` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_read_pixels(
    context: *const Context,
    target: *const Target,
    pixels: *mut u8,
    capacity: usize,
) -> i32 {
    guarded(|| {
        let context = unsafe { context.as_ref() }.ok_or_else(|| invalid("no context"))?;
        let target = unsafe { target.as_ref() }.ok_or_else(|| invalid("no target"))?;
        let data = target.read_pixels(context)?;
        if pixels.is_null() || capacity < data.len() {
            return Err(invalid("the pixel buffer is too small"));
        }
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), pixels, data.len()) };
        Ok(())
    })
}

/// # Safety
/// `target` came from a `vkr_target_create_*` call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_target_destroy(target: *mut Target) {
    if !target.is_null() {
        drop(unsafe { Box::from_raw(target) });
    }
}

/// Identity matrices and the default background.
///
/// # Safety
/// `frame` is null or valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_frame_init(frame: *mut FrameInput) {
    if let Some(frame) = unsafe { frame.as_mut() } {
        *frame = FrameInput::default();
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use super::*;

    fn last_error() -> String {
        // SAFETY: `vkr_last_error` returns this thread's message, alive until the next call.
        unsafe { CStr::from_ptr(vkr_last_error()) }
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn a_mesh_over_the_largest_buffer_fails_with_too_large_not_a_panic() {
        let Ok(context) =
            pollster::block_on(Context::with_limits(None, |l| l.max_buffer_size = 4096))
        else {
            return;
        };
        // 402 vertices of four floats (SIMD3<Float>), 4824 bytes once packed.
        let positions: Vec<f32> = (0..402).flat_map(|i| [i as f32, 0.0, 0.0, 0.0]).collect();
        let indices: Vec<u32> = (0..400).flat_map(|i| [i, i + 1, i + 2]).collect();
        let mut mesh = std::ptr::null_mut();
        // SAFETY: the arrays hold 402 vertices of stride 4 and 1200 indices.
        let code = unsafe {
            vkr_mesh_prepare(
                &context,
                positions.as_ptr(),
                std::ptr::null(),
                402,
                4,
                indices.as_ptr(),
                indices.len(),
                &mut mesh,
            )
        };
        assert_eq!(code, VKR_ERR_TOO_LARGE, "{}", last_error());
        assert!(mesh.is_null());
        assert!(last_error().contains("4824 bytes"), "{}", last_error());

        let scene = vkr_scene_create();
        let mut id = 0;
        // SAFETY: as above, with a scene from `vkr_scene_create`.
        let code = unsafe {
            vkr_scene_add_mesh(
                &context,
                scene,
                positions.as_ptr(),
                std::ptr::null(),
                402,
                4,
                indices.as_ptr(),
                indices.len(),
                &mut id,
            )
        };
        assert_eq!(code, VKR_ERR_TOO_LARGE, "{}", last_error());
        // SAFETY: the scene came from `vkr_scene_create`.
        unsafe { vkr_scene_destroy(scene) };
    }

    #[test]
    fn a_prepared_mesh_is_added_cheaply_and_outlives_its_handle() {
        let Ok(context) = Context::new_blocking(None) else {
            return;
        };
        let positions = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let indices = [0u32, 1, 2];
        let mut mesh = std::ptr::null_mut();
        // SAFETY: three vertices of stride 3 and three indices.
        let code = unsafe {
            vkr_mesh_prepare(
                &context,
                positions.as_ptr(),
                std::ptr::null(),
                3,
                3,
                indices.as_ptr(),
                3,
                &mut mesh,
            )
        };
        assert_eq!(code, VKR_OK, "{}", last_error());
        let scene = vkr_scene_create();
        let mut id = 0;
        // SAFETY: a scene and a mesh made above.
        unsafe {
            assert_eq!(vkr_scene_add_prepared_mesh(scene, mesh, &mut id), VKR_OK);
            assert_eq!(id, 1);
            assert_eq!(vkr_mesh_gpu_bytes(mesh), 3 * 12 + 3 * 4);
            vkr_mesh_destroy(mesh);
            assert_eq!(vkr_scene_gpu_bytes(scene), 3 * 12 + 3 * 4);
            vkr_scene_destroy(scene);
        }
    }
}
