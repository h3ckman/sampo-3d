// SPDX-License-Identifier: MPL-2.0
//! STL, ASCII or binary. Facet normals in the file are ignored (they're often wrong); normals
//! come from the winding. Hardened for binary files whose header starts with "solid",
//! truncated files (the triangles that are there), and NaNs. Written as binary STL, facet
//! normals from the winding.
use crate::{
    Bytes, Format, Mesh, ReadOptions, Result, Unit, UpAxis, WriteError, WriteResult, check,
    check_indices, convert, flat_part, malformed,
};

pub fn read(data: &[u8], options: &ReadOptions) -> Result<Mesh> {
    let unit = options.unit.unwrap_or(Unit::Millimeters);
    let up = options.up_axis.unwrap_or(UpAxis::Z);
    let raw = if is_binary(data) {
        binary(data, options)?
    } else {
        ascii(data, options)?
    };
    let triangles: Vec<[f32; 3]> = raw
        .into_iter()
        .map(|p| convert(p, unit.millimeters(), up))
        .collect();
    Ok(Mesh {
        parts: vec![flat_part(None, &triangles)],
        source_unit: unit,
        format: Format::Stl,
    })
}

fn is_binary(data: &[u8]) -> bool {
    if data.len() < 84 {
        return false;
    }
    let count = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
    if count.checked_mul(50).and_then(|n| n.checked_add(84)) == Some(data.len()) {
        return true;
    }
    let head = &data[..data.len().min(512)];
    let text = !head.contains(&0);
    let starts_solid = String::from_utf8_lossy(head)
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("solid");
    !(text && starts_solid)
}

fn binary(data: &[u8], options: &ReadOptions) -> Result<Vec<[f32; 3]>> {
    let mut bytes = Bytes::new(data, 80);
    let stated = bytes.u32_le()? as usize;
    let count = stated.min((data.len() - 84) / 50);
    check(count as u64, options)?;
    let mut positions = Vec::with_capacity(count * 3);
    for _ in 0..count {
        bytes.skip(12)?;
        for _ in 0..3 {
            positions.push([bytes.f32_le()?, bytes.f32_le()?, bytes.f32_le()?]);
        }
        bytes.skip(2)?;
    }
    Ok(positions)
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
