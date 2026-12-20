// SPDX-License-Identifier: MPL-2.0
//! STL, ASCII or binary. Facet normals in the file are ignored (they're often wrong); normals
//! come from the winding. Hardened for binary files whose header starts with "solid",
//! truncated files (the triangles that are there), and NaNs.
use crate::{
    Bytes, Format, Mesh, ReadOptions, Result, Unit, UpAxis, check, convert, flat_part, malformed,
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
