// SPDX-License-Identifier: MPL-2.0
//! Parity with the original PyTorch TripoSR on golden outputs (h3ckman/sampo-3d#72): the CPU and
//! GPU decoders against its density grids, and Sampo3D's meshing against its meshes.
//!
//! Opt-in: set `SAMPO3D_GOLDEN_TRIPOSR` to the folder that holds `decoder/` and one folder per
//! photo (each with `<photo>.triplane.json`, `<photo>-<n>.grid.json` and `mesh-<n>.ply`). The
//! data is private and never in git; without the variable the test says so and passes. Run it
//! in release, as the CPU decodes take minutes in debug:
//! `cargo test --release -p sampo3d-field --test golden -- --nocapture`.

use std::path::{Path, PathBuf};

use sampo3d_field::{
    DecodeOptions, Decoder, FieldGrid, GpuDecoder, Precision, PrintOptions, Triplane, decode,
    printable,
};
use sampo3d_mesh::Mesh;

const VARIABLE: &str = "SAMPO3D_GOLDEN_TRIPOSR";

/// The grid sizes the golden set has.
const RESOLUTIONS: [usize; 2] = [192, 256];

/// A decoded grid against the golden one: the worst difference relative to max(|golden|, 1),
/// and the samples on the other side of the iso level.
struct GridParity {
    worst: f32,
    flipped: usize,
}

fn grid_parity(ours: &FieldGrid, golden: &FieldGrid) -> GridParity {
    assert_eq!(ours.shape(), golden.shape());
    for a in 0..3 {
        assert!((ours.min()[a] - golden.min()[a]).abs() < 1e-6);
        assert!((ours.max()[a] - golden.max()[a]).abs() < 1e-6);
    }
    let level = golden.iso_level();
    let mut parity = GridParity {
        worst: 0.0,
        flipped: 0,
    };
    for (&a, &b) in ours.values().iter().zip(golden.values()) {
        parity.worst = parity.worst.max((a - b).abs() / b.abs().max(1.0));
        if (a > level) != (b > level) {
            parity.flipped += 1;
        }
    }
    parity
}

/// Our mesh against the reference: both are marching cubes on the same grid at the same level,
/// so every crossing point lies on the same grid edge, interpolated the same way. Ours adds a
/// middle vertex to some loops, and fans differently in ambiguous cells; the crossing points
/// should be the same set.
struct MeshParity {
    /// Reference vertices with one of ours within [`tolerance::MATCH_CELLS`].
    matched: usize,
    reference_vertices: usize,
    /// Our vertices beyond the reference's count: loop middles.
    extra_vertices: isize,
    /// Relative difference in enclosed volume and in surface area.
    volume: f64,
    area: f64,
    /// The largest difference in bounds, in cells.
    bounds_cells: f64,
}

fn mesh_parity(ours: &Mesh, reference: &Mesh, cell: f64) -> MeshParity {
    // A hash of our vertices by cell, to find each reference vertex's nearest.
    let key = |p: [f32; 3]| p.map(|c| (f64::from(c) / cell).floor() as i64);
    let mut buckets: std::collections::HashMap<[i64; 3], Vec<[f32; 3]>> = Default::default();
    for &p in &ours.positions {
        buckets.entry(key(p)).or_default().push(p);
    }
    let tolerance = tolerance::MATCH_CELLS * cell;
    let mut matched = 0;
    for &p in &reference.positions {
        let k = key(p);
        let near = (-1..=1)
            .flat_map(|dx| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| [dx, dy, dz])));
        let found = near.into_iter().any(|d| {
            buckets
                .get(&[k[0] + d[0], k[1] + d[1], k[2] + d[2]])
                .is_some_and(|list| {
                    list.iter().any(|q| {
                        let d2: f64 = (0..3)
                            .map(|a| (f64::from(p[a]) - f64::from(q[a])).powi(2))
                            .sum();
                        d2.sqrt() <= tolerance
                    })
                })
        });
        if found {
            matched += 1;
        }
    }
    let (ob, rb) = (ours.bounds().unwrap(), reference.bounds().unwrap());
    let bounds_cells = (0..3)
        .flat_map(|a| [(ob.min[a] - rb.min[a]).abs(), (ob.max[a] - rb.max[a]).abs()])
        .map(|d| f64::from(d) / cell)
        .fold(0.0, f64::max);
    MeshParity {
        matched,
        reference_vertices: reference.positions.len(),
        extra_vertices: ours.positions.len() as isize - reference.positions.len() as isize,
        volume: (ours.signed_volume() - reference.signed_volume()).abs()
            / reference.signed_volume().abs(),
        area: (ours.surface_area() - reference.surface_area()).abs() / reference.surface_area(),
        bounds_cells,
    }
}

fn read_ply(path: &Path) -> Mesh {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let model = sampo3d_formats::read(
        &bytes,
        sampo3d_formats::Format::Ply,
        &sampo3d_formats::ReadOptions::default(),
        &sampo3d_formats::NoResources,
    )
    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut mesh = Mesh::default();
    for part in &model.parts {
        mesh.append(&Mesh::from_flat(part.positions.clone(), &part.indices).unwrap());
    }
    mesh
}

/// What tolerances the golden comparison holds, set from the first run on the 13 TripoSR
/// examples (2026-12-22) with room to spare; the Ruling on h3ckman/sampo-3d#72 gives why.
mod tolerance {
    /// The CPU reference and the GPU at 32 bits against PyTorch's float32 grid, relative to
    /// max(|golden|, 1): measured 1.1e-4 to 3.3e-4. Summing in another order moves the density
    /// output by about 1e-4, and exp makes that a relative error of the same size.
    pub const F32: f32 = 1e-3;
    /// The GPU with 16-bit storage: measured 1.8e-2 to 3.1e-2.
    pub const F16: f32 = 6e-2;
    /// Samples on the other side of the iso level: measured 0 or 1 at 32 bits, at most 64 (of
    /// 16.8 million) with 16-bit storage.
    pub const FLIPPED_32: usize = 8;
    pub const FLIPPED_16: usize = 256;
    /// How near a crossing point must be to count as the reference's, in cells: ours are kept
    /// at least 0.001 of an edge from its ends, so one that close to a corner moves by up to
    /// that much.
    pub const MATCH_CELLS: f64 = 1.5e-3;
    /// Meshes: the share of reference vertices ours reproduce (measured: all), and the volume
    /// and area differences allowed (measured up to 1.8e-3 and 8.7e-4: ambiguous cells are
    /// split one way here and another in PyMCubes).
    pub const MATCHED: f64 = 0.9999;
    pub const VOLUME: f64 = 5e-3;
    pub const AREA: f64 = 3e-3;
    /// Bounds, in cells: measured 2.2e-6 at most.
    pub const BOUNDS_CELLS: f64 = 1e-3;
}

#[test]
fn triposr_golden_outputs() {
    let Some(root) = std::env::var_os(VARIABLE).map(PathBuf::from) else {
        eprintln!("skipped: set {VARIABLE} to the golden TripoSR folder to run this");
        return;
    };
    let decoder =
        Decoder::load(&root.join("decoder/triposr.decoder.json")).expect("the decoder reads");
    let mut photos: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "decoder"))
        .flat_map(|p| {
            // One folder per photo, perhaps inside a set's folder (examples-v0/<photo>).
            let has_triplane = |p: &Path| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                p.join(format!("{name}.triplane.json")).exists()
            };
            if has_triplane(&p) {
                vec![p]
            } else {
                std::fs::read_dir(&p)
                    .unwrap()
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir() && has_triplane(p))
                    .collect()
            }
        })
        .collect();
    photos.sort();
    assert!(!photos.is_empty(), "no photos under {}", root.display());

    let gpu32 = GpuDecoder::new(Precision::F32).ok();
    let gpu16 = GpuDecoder::new(Precision::F16).ok();
    if gpu32.is_none() {
        eprintln!("no GPU adapter here: the GPU comparisons are skipped");
    }
    let mut failures = Vec::new();
    let mut check = |ok: bool, what: String| {
        if !ok {
            failures.push(what);
        }
    };
    eprintln!("photo         n    decoder        worst     flipped");
    for photo in &photos {
        let name = photo.file_name().unwrap().to_string_lossy().into_owned();
        let triplane = Triplane::load(&photo.join(format!("{name}.triplane.json")))
            .expect("the triplane reads");
        for n in RESOLUTIONS {
            let golden = FieldGrid::load(&photo.join(format!("{name}-{n}.grid.json")))
                .expect("the grid reads");
            let options = DecodeOptions {
                iso_level: Some(golden.iso_level()),
                ..DecodeOptions::resolution(n)
            };
            let mut compare = |label: &str, grid: FieldGrid, worst: f32, flipped: usize| {
                let p = grid_parity(&grid, &golden);
                eprintln!(
                    "{name:<13} {n:<4} {label:<14} {:<9.2e} {}",
                    p.worst, p.flipped
                );
                check(
                    p.worst <= worst,
                    format!("{name} {n} {label}: worst {:e} > {worst:e}", p.worst),
                );
                check(
                    p.flipped <= flipped,
                    format!("{name} {n} {label}: {} flipped > {flipped}", p.flipped),
                );
            };
            // The CPU at 192 for every photo; at 256 for the first, as it takes half a minute.
            if n == 192 || photo == &photos[0] {
                compare(
                    "CPU",
                    decode(&triplane, &decoder, &options).unwrap(),
                    tolerance::F32,
                    tolerance::FLIPPED_32,
                );
            }
            if let Some(gpu) = &gpu32 {
                compare(
                    "GPU 32-bit",
                    gpu.decode(&triplane, &decoder, &options).unwrap(),
                    tolerance::F32,
                    tolerance::FLIPPED_32,
                );
            }
            if let Some(gpu) = gpu16
                .as_ref()
                .filter(|g| g.uses_half(&triplane, &decoder).unwrap_or(false))
            {
                compare(
                    "GPU 16-bit",
                    gpu.decode(&triplane, &decoder, &options).unwrap(),
                    tolerance::F16,
                    tolerance::FLIPPED_16,
                );
            }

            // Meshing: ours on the golden grid against the reference mesh.
            let reference = read_ply(&photo.join(format!("mesh-{n}.ply")));
            check(
                reference.is_watertight(),
                format!("{name} {n}: the reference mesh isn't closed"),
            );
            let ours = golden.mesh().unwrap();
            check(
                ours.is_watertight(),
                format!("{name} {n}: our mesh isn't closed"),
            );
            let cell = 1.74 / (n - 1) as f64;
            let m = mesh_parity(&ours, &reference, cell);
            let share = m.matched as f64 / m.reference_vertices as f64;
            eprintln!(
                "{name:<13} {n:<4} mesh           vertices {}/{} matched, {:+} middles, volume {:.1e}, area {:.1e}, bounds {:.1e} cells",
                m.matched, m.reference_vertices, m.extra_vertices, m.volume, m.area, m.bounds_cells
            );
            check(
                share >= tolerance::MATCHED,
                format!("{name} {n}: {share} of vertices matched"),
            );
            check(
                m.volume <= tolerance::VOLUME,
                format!("{name} {n}: volume off by {:e}", m.volume),
            );
            check(
                m.area <= tolerance::AREA,
                format!("{name} {n}: area off by {:e}", m.area),
            );
            check(
                m.bounds_cells <= tolerance::BOUNDS_CELLS,
                format!("{name} {n}: bounds off by {} cells", m.bounds_cells),
            );

            // And the printable chain closes it.
            if n == 256 {
                let (_, report) = printable(&ours, &PrintOptions::height(60.0)).unwrap();
                check(
                    report.closed,
                    format!("{name}: the printable mesh isn't closed"),
                );
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
