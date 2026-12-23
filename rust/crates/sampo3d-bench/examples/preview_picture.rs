// SPDX-License-Identifier: MPL-2.0
//! A still picture of a Name Keychain's preview beside its exact build (h3ckman/sampo-3d#84):
//! the preview's letters are separate shells that overlap where a script font's letters join,
//! with coplanar top faces, drawn by the renderer as it draws any mesh.
//!
//! `cargo run --release -p sampo3d-bench --example preview_picture -- <out.png> [text] [font]`
//! (Pacifico by default). The preview is on the left, the exact build on the right, in one
//! color, seen from above and in front.

use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use glam::{Mat4, Vec3};
use sampo3d_generators::{Context, Mesh, Preview};
use sampo3d_render::{Context as Gpu, FrameInput, Scene, Target};
use serde_json::json;

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 700;
const COLOR: [f32; 4] = [0.85, 0.45, 0.25, 1.0];

fn add(scene: &mut Scene, gpu: &Gpu, mesh: &Mesh, x: f32) {
    let positions: Vec<f32> = mesh.positions.iter().flatten().copied().collect();
    let id = scene
        .meshes()
        .add(gpu, &positions, None, 3, &mesh.flat_indices())
        .expect("the mesh uploads");
    let at = Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
    scene
        .meshes()
        .set(id, &at.to_cols_array(), COLOR, 0)
        .expect("the mesh is placed");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().expect("an output path for the PNG");
    let text = args.next().unwrap_or_else(|| "Ilmarinen".into());
    let font = args.next().unwrap_or_else(|| "pacifico".into());
    let values = json!({ "text": text, "font": font, "ring_side": "none" });
    let registry = sampo3d_catalog::registry();
    let cx = Context::default();
    let previewed = registry
        .preview("text-keychain", &values, &cx)
        .expect("it previews");
    let built = registry
        .build("text-keychain", &values, &cx)
        .expect("it builds");
    let Preview::Separate(parts) = &previewed.preview else {
        panic!("a keychain previews separately");
    };
    let bounds = previewed.bounds.expect("a preview with positions");
    let width = bounds.size()[0];
    let gap = width / 2.0 + 3.0;

    let gpu = Gpu::new_blocking(None).expect("a GPU");
    let mut scene = Scene::new();
    add(&mut scene, &gpu, &parts[0].mesh, -gap);
    add(&mut scene, &gpu, &built.parts.parts[0].mesh, gap);

    let span = 2.0 * gap + width;
    let view = look_at_mat4(
        Vec3::new(0.0, -0.42 * span, 0.62 * span),
        Vec3::ZERO,
        Vec3::Z,
    );
    let projection = perspective(
        36f32.to_radians(),
        WIDTH as f32 / HEIGHT as f32,
        1.0,
        10.0 * span,
    );
    let frame = FrameInput {
        view: view.to_cols_array(),
        projection: projection.to_cols_array(),
        background: [0.95, 0.95, 0.96, 1.0],
    };
    let mut target = Target::offscreen(&gpu, WIDTH, HEIGHT).expect("an offscreen target");
    target
        .draw(&gpu, &mut scene, &frame)
        .expect("the scene draws");
    let pixels = target.read_pixels(&gpu).expect("the pixels read back");
    let mut encoder = png::Encoder::new(
        std::fs::File::create(&out).expect("the PNG file"),
        WIDTH,
        HEIGHT,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&pixels))
        .expect("the PNG writes");
    eprintln!(
        "{out}: preview (left, {} triangles, {} shells' worth of letters) and exact build (right, {} triangles)",
        parts[0].mesh.triangle_count(),
        text.chars().filter(|c| !c.is_whitespace()).count(),
        built.parts.parts[0].mesh.triangle_count()
    );
}
