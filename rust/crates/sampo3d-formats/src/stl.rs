// SPDX-License-Identifier: MPL-2.0
//! STL, ASCII or binary. Facet normals in the file are ignored (they're often wrong); normals
//! come from the winding. Hardened for binary files whose header starts with "solid",
//! truncated files (the triangles that are there), and NaNs. A binary file streams from its
//! source, a record at a time. Written as binary STL, facet normals from the winding.
use std::collections::HashMap;
use std::io::{BufReader, Read, Seek, SeekFrom};

use crate::{
    Format, Mesh, Part, ReadOptions, Result, Unit, UpAxis, WriteError, WriteResult, check,
    check_indices, convert, face_normal, malformed, reduce, unreadable,
};

/// One triangle's corners, in millimeters with Z up.
pub(crate) type Triangle = [[f32; 3]; 3];

pub fn read_from(mut source: impl Read + Seek, options: &ReadOptions) -> Result<Mesh> {
    let unit = options.unit.unwrap_or(Unit::Millimeters);
    let length = source.seek(SeekFrom::End(0)).map_err(unreadable)?;
    source.rewind().map_err(unreadable)?;
    let mut head = Vec::with_capacity(512);
    (&mut source)
        .take(512)
        .read_to_end(&mut head)
        .map_err(unreadable)?;
    let mut triangles = if is_binary(&head, length) {
        let stated = u64::from(u32::from_le_bytes([head[80], head[81], head[82], head[83]]));
        let count = stated.min((length - 84) / 50);
        check(count, options)?;
        Triangles::Binary { source, count }
    } else {
        source.rewind().map_err(unreadable)?;
        let mut data = Vec::new();
        source.read_to_end(&mut data).map_err(unreadable)?;
        Triangles::Ascii(ascii(&data, options)?)
    };
    let scale = unit.millimeters();
    let up = options.up_axis.unwrap_or(UpAxis::Z);
    let count = triangles.count();
    let (part, reduced_from) = match options.target_triangles {
        Some(target) if count > target => (
            reduce::stream(target, |visit| triangles.visit(scale, up, visit))?,
            Some(count),
        ),
        _ if options.read_normals => (flat(&mut triangles, scale, up)?, None),
        _ => (welded(&mut triangles, scale, up)?, None),
    };
    Ok(Mesh {
        parts: vec![part],
        source_unit: unit,
        format: Format::Stl,
        reduced_from,
    })
}

/// A file's triangles, in its own unit and axes.
enum Triangles<R> {
    /// The records of a binary file, read from the source on each visit.
    Binary { source: R, count: u64 },
    /// An ASCII file's corners, three a triangle.
    Ascii(Vec<[f32; 3]>),
}

impl<R: Read + Seek> Triangles<R> {
    fn count(&self) -> u64 {
        match self {
            Triangles::Binary { count, .. } => *count,
            Triangles::Ascii(corners) => (corners.len() / 3) as u64,
        }
    }

    /// Calls `body` with every triangle whose corners are all finite, converted to
    /// millimeters with Z up.
    fn visit(&mut self, scale: f32, up: UpAxis, body: &mut dyn FnMut(Triangle)) -> Result<()> {
        let mut corners = |t: [[f32; 3]; 3]| {
            if t.iter().flatten().all(|v| v.is_finite()) {
                body(t.map(|p| convert(p, scale, up)));
            }
        };
        match self {
            Triangles::Binary { source, count } => {
                source.seek(SeekFrom::Start(84)).map_err(unreadable)?;
                let mut reader = BufReader::with_capacity(1 << 16, &mut *source);
                let mut record = [0u8; 50];
                for _ in 0..*count {
                    reader.read_exact(&mut record).map_err(unreadable)?;
                    let number = |k: usize| {
                        let at = 12 + k * 4;
                        f32::from_le_bytes([
                            record[at],
                            record[at + 1],
                            record[at + 2],
                            record[at + 3],
                        ])
                    };
                    corners([0, 1, 2].map(|c| [0, 1, 2].map(|k| number(c * 3 + k))));
                }
            }
            Triangles::Ascii(points) => {
                for t in points.as_chunks::<3>().0 {
                    corners(*t);
                }
            }
        }
        Ok(())
    }
}

/// Unshared corners with flat normals: three vertices a triangle.
fn flat<R: Read + Seek>(triangles: &mut Triangles<R>, scale: f32, up: UpAxis) -> Result<Part> {
    let capacity = usize::try_from(triangles.count()).unwrap_or(usize::MAX) * 3;
    let mut positions = Vec::with_capacity(capacity);
    let mut normals = Vec::with_capacity(capacity);
    triangles.visit(scale, up, &mut |t| {
        let n = face_normal(t[0], t[1], t[2]);
        positions.extend_from_slice(&t);
        normals.extend_from_slice(&[n, n, n]);
    })?;
    let indices = (0..positions.len() as u32).collect();
    Ok(Part {
        positions,
        normals: Some(normals),
        indices,
        ..Part::default()
    })
}

/// Corners that are the same point shared, with no normals.
fn welded<R: Read + Seek>(triangles: &mut Triangles<R>, scale: f32, up: UpAxis) -> Result<Part> {
    let capacity = usize::try_from(triangles.count()).unwrap_or(usize::MAX);
    // A closed mesh has two more corners than half its triangles (Euler); room for a few more
    // saves growing the map at the end.
    let corners = capacity / 2 + capacity / 64 + 16;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(corners);
    let mut indices = Vec::with_capacity(capacity * 3);
    let mut index: HashMap<[u32; 3], u32> = HashMap::with_capacity(corners);
    triangles.visit(scale, up, &mut |t| {
        for p in t {
            // + 0.0 makes -0.0 the same point as 0.0.
            let key = p.map(|v| (v + 0.0).to_bits());
            let i = *index.entry(key).or_insert_with(|| {
                positions.push(p);
                (positions.len() - 1) as u32
            });
            indices.push(i);
        }
    })?;
    Ok(Part {
        positions,
        indices,
        ..Part::default()
    })
}

/// Whether a file is binary, from its first 512 bytes and its length: a length that matches
/// the stated count, or text that doesn't start with "solid".
fn is_binary(head: &[u8], length: u64) -> bool {
    if length < 84 || head.len() < 84 {
        return false;
    }
    let count = u64::from(u32::from_le_bytes([head[80], head[81], head[82], head[83]]));
    if count * 50 + 84 == length {
        return true;
    }
    let text = !head.contains(&0);
    let starts_solid = String::from_utf8_lossy(head)
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("solid");
    !(text && starts_solid)
}

fn ascii(data: &[u8], options: &ReadOptions) -> Result<Vec<[f32; 3]>> {
    let text = String::from_utf8_lossy(data);
    let mut tokens = text.split_ascii_whitespace();
    let mut positions = Vec::new();
    while let Some(token) = tokens.next() {
        if !token.eq_ignore_ascii_case("vertex") {
            continue;
        }
        let mut number = || tokens.next().and_then(|t| t.parse::<f32>().ok());
        let (Some(x), Some(y), Some(z)) = (number(), number(), number()) else {
            return malformed("a vertex without three numbers");
        };
        positions.push([x, y, z]);
        if positions.len() % 3 == 0 {
            check((positions.len() / 3) as u64, options)?;
        }
    }
    if positions.is_empty() {
        return malformed("no vertices");
    }
    positions.truncate(positions.len() - positions.len() % 3);
    Ok(positions)
}

/// The 80-byte binary header: the caller's text, cut to 80 bytes at a character boundary and
/// padded with zeros. A header starting "solid" makes some readers take the file for ASCII, so
/// it's written after "binary ".
fn header_bytes(header: &str) -> [u8; 80] {
    let text = if header.starts_with("solid") {
        format!("binary {header}")
    } else {
        header.to_owned()
    };
    let mut end = text.len().min(80);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = [0u8; 80];
    out[..end].copy_from_slice(&text.as_bytes()[..end]);
    out
}

pub fn write(positions: &[[f32; 3]], indices: &[u32], header: &str) -> WriteResult<Vec<u8>> {
    check_indices(positions, indices)?;
    let count = indices.len() / 3;
    let stated = u32::try_from(count).map_err(|_| WriteError::TooLarge(count as u64))?;
    let mut out = Vec::with_capacity(84 + count * 50);
    out.extend_from_slice(&header_bytes(header));
    out.extend_from_slice(&stated.to_le_bytes());
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| positions[i as usize]);
        let normal = facet_normal(a, b, c);
        for v in [normal, a, b, c] {
            for x in v {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    Ok(out)
}

/// The unit normal of a triangle by its winding, computed in `f64`; zero for a sliver.
fn facet_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let d = |p: [f32; 3], q: [f32; 3]| [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(q[k]));
    let (u, v) = (d(b, a), d(c, a));
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length > 0.0 {
        n.map(|x| (x / length) as f32)
    } else {
        [0.0; 3]
    }
}
