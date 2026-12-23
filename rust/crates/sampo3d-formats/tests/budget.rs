// SPDX-License-Identifier: MPL-2.0
//! Reading within a memory budget (h3ckman/sampo-3d#69): the heap's peak while reading, counted by
//! this test binary's allocator. Every test takes one lock, so no other test's allocations
//! count toward a peak.
use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use sampo3d_formats::{
    Format, IDENTITY, Mesh, NoResources, ReadOptions, ThreeMfObject, ThreeMfPackage, read,
    read_from,
};

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALONE: Mutex<()> = Mutex::new(());
static FILES: AtomicUsize = AtomicUsize::new(0);

/// Runs a test alone in this binary (a failed one doesn't stop the rest).
fn alone() -> MutexGuard<'static, ()> {
    ALONE.lock().unwrap_or_else(|e| e.into_inner())
}

// SAFETY: every call goes straight to `System`; the counters only add and subtract its sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(now, Ordering::Relaxed);
        // SAFETY: the caller's layout, passed on.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: `ptr` came from `alloc` with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // Both blocks may be live while the bytes move.
        let now = CURRENT.fetch_add(new_size, Ordering::Relaxed) + new_size;
        PEAK.fetch_max(now, Ordering::Relaxed);
        // SAFETY: the caller's pointer, layout and size, passed on.
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
        moved
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most the heap grew while `body` ran, in bytes.
fn peak<T>(body: impl FnOnce() -> T) -> (T, usize) {
    let start = CURRENT.load(Ordering::Relaxed);
    PEAK.store(start, Ordering::Relaxed);
    let value = body();
    (value, PEAK.load(Ordering::Relaxed) - start)
}

/// A bumpy sphere's triangles, about `triangles` of them, each given to `body`.
fn sphere(triangles: usize, mut body: impl FnMut([[f32; 3]; 3])) {
    let segments = ((triangles as f64 / 2.0).sqrt().round() as usize).max(3);
    let rings = (triangles / (2 * segments)).max(2);
    let point = |i: usize, j: usize| {
        let t = std::f32::consts::PI * i as f32 / rings as f32;
        let p = std::f32::consts::TAU * (j % segments) as f32 / segments as f32;
        let r = 30.0 * (1.0 + 0.04 * (7.0 * t).sin() * (9.0 * p).cos());
        [
            r * t.sin() * p.cos() + 30.0,
            r * t.sin() * p.sin() + 30.0,
            r * t.cos() + 30.0,
        ]
    };
    for i in 0..rings {
        for j in 0..segments {
            let (a, b, c, d) = (
                point(i, j),
                point(i, j + 1),
                point(i + 1, j),
                point(i + 1, j + 1),
            );
            body([a, c, b]);
            body([b, c, d]);
        }
    }
}

/// A binary STL of [`sphere`] in the temporary folder, written a triangle at a time.
fn sphere_stl(triangles: usize) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "sampo3d-budget-{}-{}-{triangles}.stl",
        std::process::id(),
        FILES.fetch_add(1, Ordering::Relaxed)
    ));
    let mut count = 0u32;
    sphere(triangles, |_| count += 1);
    let mut out = BufWriter::new(File::create(&path).unwrap());
    out.write_all(&[0; 80]).unwrap();
    out.write_all(&count.to_le_bytes()).unwrap();
    sphere(triangles, |t| {
        out.write_all(&[0; 12]).unwrap();
        for v in t.as_flattened() {
            out.write_all(&v.to_le_bytes()).unwrap();
        }
        out.write_all(&[0; 2]).unwrap();
    });
    out.flush().unwrap();
    path
}

fn read_file(path: &PathBuf, options: &ReadOptions) -> Mesh {
    read_from(
        File::open(path).unwrap(),
        Format::Stl,
        options,
        &NoResources,
    )
    .unwrap()
}

#[test]
fn a_million_triangle_stl_reads_to_a_preview_within_60_mb() {
    let _alone = alone();
    let path = sphere_stl(1_000_000);
    let options = ReadOptions {
        target_triangles: Some(150_000),
        ..ReadOptions::default()
    };
    let (mesh, bytes) = peak(|| read_file(&path, &options));
    std::fs::remove_file(&path).unwrap();
    let part = &mesh.parts[0];
    println!(
        "preview: {} of {:?} triangles, {} vertices, heap peak {:.1} MB",
        mesh.triangle_count(),
        mesh.reduced_from,
        part.positions.len(),
        bytes as f64 / 1e6
    );
    assert_eq!(mesh.reduced_from, Some(999_698));
    assert!((100_000..=150_000).contains(&mesh.triangle_count()));
    assert!(part.normals.is_none() && part.colors.is_none());
    assert!(bytes < 60_000_000, "{bytes} bytes");
    // The preview keeps the sphere's size: within a cell of 60 mm across.
    let (lo, hi) = mesh.bounds().unwrap();
    for k in 0..3 {
        assert!((hi[k] - lo[k] - 60.0).abs() < 3.0, "{lo:?} {hi:?}");
    }
}

#[test]
fn a_full_read_without_normals_shares_corners() {
    let _alone = alone();
    let path = sphere_stl(300_000);
    let (flat, flat_bytes) = peak(|| read_file(&path, &ReadOptions::default()));
    let options = ReadOptions {
        read_normals: false,
        ..ReadOptions::default()
    };
    let (shared, shared_bytes) = peak(|| read_file(&path, &options));
    std::fs::remove_file(&path).unwrap();
    println!(
        "300k full read: heap peak {:.1} MB with normals, {:.1} MB without",
        flat_bytes as f64 / 1e6,
        shared_bytes as f64 / 1e6
    );
    assert_eq!(flat.triangle_count(), shared.triangle_count());
    let (a, b) = (&flat.parts[0], &shared.parts[0]);
    assert_eq!(a.positions.len(), a.indices.len());
    assert!(b.normals.is_none());
    // A closed sphere: about half as many corners as triangles.
    assert!(
        b.positions.len() < b.indices.len() / 5,
        "{}",
        b.positions.len()
    );
    for (t, u) in a.indices.chunks(3).zip(b.indices.chunks(3)) {
        for (&i, &j) in t.iter().zip(u) {
            assert_eq!(a.positions[i as usize], b.positions[j as usize]);
        }
    }
    // Positions, flat normals and indices are 84 bytes a triangle.
    assert!(flat_bytes < flat.triangle_count() * 90, "{flat_bytes}");
    assert!(shared_bytes < flat_bytes / 2, "{shared_bytes}");
}

#[test]
fn streaming_and_in_memory_reads_agree() {
    let _alone = alone();
    let path = sphere_stl(2_000);
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    for options in [
        ReadOptions::default(),
        ReadOptions {
            read_normals: false,
            ..ReadOptions::default()
        },
        ReadOptions {
            target_triangles: Some(500),
            ..ReadOptions::default()
        },
    ] {
        let streamed = read_from(
            std::io::Cursor::new(&bytes),
            Format::Stl,
            &options,
            &NoResources,
        )
        .unwrap();
        let whole = read(&bytes, Format::Stl, &options, &NoResources).unwrap();
        assert_eq!(streamed, whole);
    }
}

#[test]
fn a_file_within_its_target_is_read_as_it_is() {
    let _alone = alone();
    let path = sphere_stl(2_000);
    let options = ReadOptions {
        target_triangles: Some(10_000),
        ..ReadOptions::default()
    };
    let mesh = read_file(&path, &options);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(mesh.reduced_from, None);
    assert!(mesh.parts[0].normals.is_some());
}

#[test]
fn a_3mf_is_reduced_part_by_part_after_reading() {
    let _alone = alone();
    let mut positions = Vec::new();
    sphere(20_000, |t| positions.extend_from_slice(&t));
    let indices: Vec<u32> = (0..positions.len() as u32).collect();
    let object = |name: &str| ThreeMfObject {
        name: name.into(),
        positions: positions.clone(),
        indices: indices.clone(),
        transform: IDENTITY,
    };
    let bytes = ThreeMfPackage {
        objects: vec![object("a"), object("b")],
        metadata: Vec::new(),
        namespaces: Vec::new(),
        thumbnail: None,
    }
    .write()
    .unwrap();
    let options = ReadOptions {
        target_triangles: Some(4_000),
        ..ReadOptions::default()
    };
    let mesh = read(&bytes, Format::ThreeMf, &options, &NoResources).unwrap();
    assert_eq!(mesh.reduced_from, Some(2 * indices.len() as u64 / 3));
    assert_eq!(mesh.parts.len(), 2);
    for (part, index) in mesh.parts.iter().zip([0, 1]) {
        assert!(part.triangle_count() <= 2_000 && part.triangle_count() > 500);
        assert_eq!(part.build_item.map(|i| i.index), Some(index));
    }
}

#[test]
fn an_unreadable_source_says_so() {
    let _alone = alone();
    struct Broken;
    impl std::io::Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("the disk went away"))
        }
    }
    impl std::io::Seek for Broken {
        fn seek(&mut self, _: std::io::SeekFrom) -> std::io::Result<u64> {
            Ok(1_000)
        }
    }
    let error = read_from(Broken, Format::Stl, &ReadOptions::default(), &NoResources);
    assert_eq!(
        error,
        Err(sampo3d_formats::FormatError::Unreadable(
            "the disk went away".into()
        ))
    );
}
