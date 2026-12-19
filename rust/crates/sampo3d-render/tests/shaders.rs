// SPDX-License-Identifier: MPL-2.0
//! Every layer's WGSL, composed as the layer composes it, parses and validates with naga, so
//! shader mistakes fail without a GPU.

const FRAME: &str = include_str!("../shaders/frame.wgsl");
const OBJECTS: &str = include_str!("../shaders/objects.wgsl");

fn validate(name: &str, parts: &[&str]) {
    let source = parts.join("\n");
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{name}: {e:?}"));
}

#[test]
fn layer_shaders_validate() {
    assert_eq!(FRAME, sampo3d_render::FRAME_WGSL);
    validate(
        "meshes",
        &[FRAME, OBJECTS, include_str!("../shaders/meshes.wgsl")],
    );
    validate(
        "handles",
        &[FRAME, OBJECTS, include_str!("../shaders/handles.wgsl")],
    );
    validate("bed", &[FRAME, include_str!("../shaders/bed.wgsl")]);
}

#[test]
fn the_gcode_shader_validates_with_the_sizes_the_layer_uploads() {
    let gcode = include_str!("../shaders/gcode.wgsl");
    assert_eq!(gcode, sampo3d_render::layers::gcode::GCODE_WGSL);
    validate("gcode", &[FRAME, gcode]);
    let source = [FRAME, gcode].join("\n");
    let module = naga::front::wgsl::parse_str(&source).expect("parsed above");
    let mut names: Vec<_> = module
        .entry_points
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "bead_vertex",
            "grid_vertex",
            "line_fragment",
            "marker_vertex",
            "shaded_fragment",
            "travel_vertex"
        ]
    );
    let size = |name: &str| {
        module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .expect(name)
            .1
            .inner
            .size(module.to_ctx())
    };
    assert_eq!(
        (size("GCode"), size("Palette"), size("Segment")),
        (64, 4752, 16)
    );
}
