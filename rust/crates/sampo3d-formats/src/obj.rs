// SPDX-License-Identifier: MPL-2.0
//! Wavefront OBJ with MTL colours: `v` (with optional RGB), `vn`, `f` (any polygon, fanned;
//! `v`, `v/t`, `v//n`, `v/t/n`; negative indices), `o` and `g` (parts), `usemtl`, `mtllib`
//! (`Kd`, `d`, `Tr`). Millimetres and Z up unless the options say otherwise.
use std::collections::HashMap;

use crate::{
    Format, Mesh, Part, ReadOptions, Resources, Result, Unit, UpAxis, check, convert,
    convert_normal, linear_from_srgb, malformed, normalize,
};

#[derive(Default)]
struct Builder {
    name: Option<String>,
    material: Option<String>,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    has_normals: bool,
    has_colors: bool,
    indices: Vec<u32>,
}

impl Builder {
    fn new(name: Option<String>, material: Option<String>) -> Self {
        Builder {
            name,
            material,
            has_normals: true,
            ..Builder::default()
        }
    }
}

fn index(token: &str, count: usize) -> Result<Option<usize>> {
    if token.is_empty() {
        return Ok(None);
    }
    let Ok(value) = token.parse::<i64>() else {
        return malformed(format!("an index \"{token}\""));
    };
    let resolved = if value < 0 {
        count as i64 + value
    } else {
        value - 1
    };
    if resolved < 0 || resolved >= count as i64 {
        return malformed(format!("index {value} out of range"));
    }
    Ok(Some(resolved as usize))
}

fn floats<'a>(fields: impl Iterator<Item = &'a str>) -> Vec<f32> {
    fields.map_while(|f| f.parse::<f32>().ok()).collect()
}

pub fn read(data: &[u8], options: &ReadOptions, resources: &dyn Resources) -> Result<Mesh> {
    let unit = options.unit.unwrap_or(Unit::Millimeters);
    let up = options.up_axis.unwrap_or(UpAxis::Z);
    let text = String::from_utf8_lossy(data);
    let mut vertices: Vec<[f32; 3]> = Vec::new();
    let mut vertex_colors: Vec<Option<[f32; 3]>> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut materials: HashMap<String, [f32; 4]> = HashMap::new();
    let mut parts: Vec<Builder> = Vec::new();
    let mut current = Builder::new(None, None);
    let mut triangles: u64 = 0;

    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("");
        let mut fields = line.split_ascii_whitespace();
        let Some(keyword) = fields.next() else {
            continue;
        };
        match keyword {
            "v" => {
                let values = floats(fields);
                if values.len() < 3 {
                    return malformed("a vertex without three numbers");
                }
                vertices.push([values[0], values[1], values[2]]);
                vertex_colors.push((values.len() >= 6).then(|| [values[3], values[4], values[5]]));
            }
            "vn" => {
                let values = floats(fields);
                if values.len() < 3 {
                    return malformed("a normal without three numbers");
                }
                normals.push([values[0], values[1], values[2]]);
            }
            "f" => {
                let mut corners = Vec::new();
                for field in fields {
                    let pieces: Vec<&str> = field.split('/').collect();
                    let Some(v) = index(pieces[0], vertices.len())? else {
                        return malformed("a face corner without a vertex");
                    };
                    let n = if pieces.len() >= 3 {
                        index(pieces[2], normals.len())?
                    } else {
                        None
                    };
                    corners.push((v, n));
                }
                if corners.len() < 3 {
                    continue;
                }
                triangles += corners.len() as u64 - 2;
                check(triangles, options)?;
                let base = current.positions.len() as u32;
                for &(v, n) in &corners {
                    current
                        .positions
                        .push(convert(vertices[v], unit.millimeters(), up));
                    match n {
                        Some(n) => current
                            .normals
                            .push(convert_normal(normalize(normals[n]), up)),
                        None => {
                            current.has_normals = false;
                            current.normals.push([0.0; 3]);
                        }
                    }
                    match vertex_colors[v] {
                        Some(c) => {
                            current.has_colors = true;
                            current.colors.push([
                                linear_from_srgb(c[0]),
                                linear_from_srgb(c[1]),
                                linear_from_srgb(c[2]),
                                1.0,
                            ]);
                        }
                        None => current.colors.push([1.0; 4]),
                    }
                }
                for k in 1..corners.len() as u32 - 1 {
                    current
                        .indices
                        .extend_from_slice(&[base, base + k, base + k + 1]);
                }
            }
            "o" | "g" => {
                let name = fields.collect::<Vec<_>>().join(" ");
                let material = current.material.clone();
                if !current.indices.is_empty() {
                    parts.push(std::mem::replace(&mut current, Builder::new(None, None)));
                }
                current = Builder::new((!name.is_empty()).then_some(name), material);
            }
            "usemtl" => {
                let name = fields.collect::<Vec<_>>().join(" ");
                if current.indices.is_empty() {
                    current.material = Some(name);
                } else {
                    let part_name = current.name.clone();
                    parts.push(std::mem::replace(
                        &mut current,
                        Builder::new(part_name, Some(name)),
                    ));
                }
            }
            "mtllib" => {
                for file in fields {
                    if let Some(library) = resources.load(file) {
                        materials.extend(parse_mtl(&library));
                    }
                }
            }
            _ => {}
        }
    }
    if !current.indices.is_empty() {
        parts.push(current);
    }
    let parts = parts
        .into_iter()
        .map(|b| Part {
            color: b.material.as_ref().and_then(|m| materials.get(m).copied()),
            name: b.name,
            normals: b.has_normals.then_some(b.normals),
            colors: b.has_colors.then_some(b.colors),
            positions: b.positions,
            indices: b.indices,
            build_item: None,
        })
        .collect();
    Ok(Mesh {
        parts,
        source_unit: unit,
        format: Format::Obj,
        reduced_from: None,
    })
}

/// Diffuse colours (`Kd`, sRGB) by material name as linear RGBA, with `d` or `Tr` for opacity.
pub fn parse_mtl(data: &[u8]) -> HashMap<String, [f32; 4]> {
    let mut result = HashMap::new();
    let mut name: Option<String> = None;
    for line in String::from_utf8_lossy(data).lines() {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            Some("newmtl") => {
                let n = fields.collect::<Vec<_>>().join(" ");
                result.insert(n.clone(), [0.8, 0.8, 0.8, 1.0]);
                name = Some(n);
            }
            Some("Kd") => {
                let values = floats(fields);
                if let (Some(n), true) = (&name, values.len() >= 3) {
                    let alpha = result.get(n).map_or(1.0, |c| c[3]);
                    result.insert(
                        n.clone(),
                        [
                            linear_from_srgb(values[0]),
                            linear_from_srgb(values[1]),
                            linear_from_srgb(values[2]),
                            alpha,
                        ],
                    );
                }
            }
            Some(keyword @ ("d" | "Tr")) => {
                let values = floats(fields);
                if let (Some(n), Some(&v)) = (&name, values.first())
                    && let Some(c) = result.get_mut(n)
                {
                    c[3] = if keyword == "d" { v } else { 1.0 - v };
                }
            }
            _ => {}
        }
    }
    result
}
