// SPDX-License-Identifier: MPL-2.0
//! glTF 2.0 as `.gltf` (JSON with `data:` or neighbouring buffers) or `.glb`. Metres and Y up,
//! as the specification says, unless the options override them. Reads the default scene's node
//! tree (matrices or translation, rotation, scale), triangle primitives (`POSITION`, `NORMAL`,
//! `COLOR_0`, indices), and each material's `baseColorFactor`.
use std::collections::{HashMap, HashSet};

use base64::Engine;
use serde::Deserialize;

use crate::{
    Bytes, Format, Mesh, Part, ReadOptions, Resources, Result, Unit, UpAxis, check, convert,
    convert_normal, malformed, normalize,
};

#[derive(Deserialize)]
struct Document {
    scene: Option<usize>,
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    nodes: Vec<Node>,
    #[serde(default)]
    meshes: Vec<MeshDef>,
    #[serde(default)]
    accessors: Vec<Accessor>,
    #[serde(default, rename = "bufferViews")]
    buffer_views: Vec<BufferView>,
    #[serde(default)]
    buffers: Vec<Buffer>,
    #[serde(default)]
    materials: Vec<Material>,
}

#[derive(Deserialize)]
struct Scene {
    #[serde(default)]
    nodes: Vec<usize>,
}

#[derive(Deserialize)]
struct Node {
    name: Option<String>,
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
    matrix: Option<Vec<f32>>,
    translation: Option<Vec<f32>>,
    rotation: Option<Vec<f32>>,
    scale: Option<Vec<f32>>,
}

#[derive(Deserialize)]
struct MeshDef {
    name: Option<String>,
    primitives: Vec<Primitive>,
}

#[derive(Deserialize)]
struct Primitive {
    attributes: HashMap<String, usize>,
    indices: Option<usize>,
    material: Option<usize>,
    mode: Option<u32>,
}

#[derive(Deserialize)]
struct Accessor {
    #[serde(rename = "bufferView")]
    buffer_view: Option<usize>,
    #[serde(rename = "byteOffset", default)]
    byte_offset: usize,
    #[serde(rename = "componentType")]
    component_type: u32,
    count: usize,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct BufferView {
    buffer: usize,
    #[serde(rename = "byteOffset", default)]
    byte_offset: usize,
    #[serde(rename = "byteLength")]
    byte_length: usize,
    #[serde(rename = "byteStride")]
    byte_stride: Option<usize>,
}

#[derive(Deserialize)]
struct Buffer {
    uri: Option<String>,
}

#[derive(Deserialize)]
struct Material {
    #[serde(rename = "pbrMetallicRoughness")]
    pbr: Option<Pbr>,
}

#[derive(Deserialize)]
struct Pbr {
    #[serde(rename = "baseColorFactor")]
    base_color_factor: Option<Vec<f32>>,
}

type Matrix = [f32; 16];
const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn local_matrix(node: &Node) -> Matrix {
    if let Some(m) = node
        .matrix
        .as_ref()
        .and_then(|m| <[f32; 16]>::try_from(m.as_slice()).ok())
    {
        return m;
    }
    let t = node
        .translation
        .as_deref()
        .filter(|t| t.len() == 3)
        .unwrap_or(&[0.0, 0.0, 0.0]);
    let q = node
        .rotation
        .as_deref()
        .filter(|q| q.len() == 4)
        .unwrap_or(&[0.0, 0.0, 0.0, 1.0]);
    let s = node
        .scale
        .as_deref()
        .filter(|s| s.len() == 3)
        .unwrap_or(&[1.0, 1.0, 1.0]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [
        r[0] * s[0],
        r[1] * s[0],
        r[2] * s[0],
        0.0,
        r[3] * s[1],
        r[4] * s[1],
        r[5] * s[1],
        0.0,
        r[6] * s[2],
        r[7] * s[2],
        r[8] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum();
        }
    }
    out
}

fn transform_point(m: &Matrix, p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn transform_direction(m: &Matrix, v: [f32; 3]) -> [f32; 3] {
    [
        m[0] * v[0] + m[4] * v[1] + m[8] * v[2],
        m[1] * v[0] + m[5] * v[1] + m[9] * v[2],
        m[2] * v[0] + m[6] * v[1] + m[10] * v[2],
    ]
}

fn determinant(m: &Matrix) -> f32 {
    m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2])
}

struct Reader<'a> {
    document: &'a Document,
    buffers: Vec<Vec<u8>>,
}

impl Reader<'_> {
    fn layout(&self, index: usize) -> Result<(&Accessor, &[u8], usize, usize, usize)> {
        let accessor = self.document.accessors.get(index);
        let view = accessor
            .and_then(|a| a.buffer_view)
            .and_then(|v| self.document.buffer_views.get(v));
        let (Some(accessor), Some(view)) = (accessor, view) else {
            return malformed(format!("accessor {index}"));
        };
        let Some(buffer) = self.buffers.get(view.buffer) else {
            return malformed(format!("accessor {index}'s buffer"));
        };
        let components = match accessor.kind.as_str() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return malformed(format!("accessor {index}'s type")),
        };
        let size = match accessor.component_type {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return malformed(format!("accessor {index}'s component type")),
        };
        let stride = view.byte_stride.unwrap_or(components * size);
        let start = view.byte_offset + accessor.byte_offset;
        if accessor.count > 0 {
            let end = start + stride * (accessor.count - 1) + components * size;
            if end > buffer.len() || end > view.byte_offset + view.byte_length {
                return malformed(format!("accessor {index} runs past its buffer"));
            }
        }
        Ok((accessor, buffer, start, stride, components))
    }

    fn scalars(&self, index: usize) -> Result<Vec<u32>> {
        let (accessor, buffer, start, stride, _) = self.layout(index)?;
        (0..accessor.count)
            .map(|i| {
                let mut b = Bytes::new(buffer, start + i * stride);
                Ok(match accessor.component_type {
                    5121 => u8::from_le_bytes(b.take()?) as u32,
                    5123 => u16::from_le_bytes(b.take()?) as u32,
                    5125 => b.u32_le()?,
                    _ => return malformed(format!("index accessor {index}'s type")),
                })
            })
            .collect()
    }

    fn vectors(&self, index: usize) -> Result<Vec<[f32; 4]>> {
        let (accessor, buffer, start, stride, components) = self.layout(index)?;
        (0..accessor.count)
            .map(|i| {
                let mut b = Bytes::new(buffer, start + i * stride);
                let mut value = [0.0, 0.0, 0.0, 1.0];
                for c in value.iter_mut().take(components) {
                    *c = match accessor.component_type {
                        5126 => b.f32_le()?,
                        5121 => u8::from_le_bytes(b.take()?) as f32 / 255.0,
                        5123 => u16::from_le_bytes(b.take()?) as f32 / 65535.0,
                        _ => return malformed(format!("accessor {index}'s component type")),
                    };
                }
                Ok(value)
            })
            .collect()
    }
}

pub fn read(data: &[u8], options: &ReadOptions, resources: &dyn Resources) -> Result<Mesh> {
    let (json, binary) = if data.starts_with(b"glTF") {
        let mut b = Bytes::new(data, 12);
        let length = b.u32_le()? as usize;
        if b.u32_le()? != 0x4E4F_534A || b.offset + length > data.len() {
            return malformed("a GLB without a JSON chunk");
        }
        let json = &data[b.offset..b.offset + length];
        b.skip(length)?;
        let mut binary = None;
        if data.len() - b.offset >= 8 {
            let bin_length = b.u32_le()? as usize;
            if b.u32_le()? == 0x004E_4942 && b.offset + bin_length <= data.len() {
                binary = Some(data[b.offset..b.offset + bin_length].to_vec());
            }
        }
        (json, binary)
    } else {
        (data, None)
    };
    let document: Document = serde_json::from_slice(json)
        .map_err(|e| crate::FormatError::Malformed(format!("glTF JSON: {e}")))?;

    let mut buffers = Vec::with_capacity(document.buffers.len());
    for (index, buffer) in document.buffers.iter().enumerate() {
        let bytes = match &buffer.uri {
            Some(uri) if uri.starts_with("data:") => {
                uri.split_once(',').and_then(|(_, payload)| {
                    base64::engine::general_purpose::STANDARD
                        .decode(payload)
                        .ok()
                })
            }
            Some(uri) => resources.load(&percent_decode(uri)),
            None => binary.clone(),
        };
        let Some(bytes) = bytes else {
            return malformed(format!("buffer {index} is missing"));
        };
        buffers.push(bytes);
    }
    let reader = Reader {
        document: &document,
        buffers,
    };

    let unit = options.unit.unwrap_or(Unit::Meters);
    let up = options.up_axis.unwrap_or(UpAxis::Y);
    let mut parts = Vec::new();
    let mut triangles: u64 = 0;

    let roots: Vec<usize> = match document.scenes.get(document.scene.unwrap_or(0)) {
        Some(scene) => scene.nodes.clone(),
        None => {
            let children: HashSet<usize> = document
                .nodes
                .iter()
                .flat_map(|n| n.children.iter().copied())
                .collect();
            (0..document.nodes.len())
                .filter(|i| !children.contains(i))
                .collect()
        }
    };
    let mut stack: Vec<(usize, Matrix, usize)> =
        roots.into_iter().rev().map(|r| (r, IDENTITY, 0)).collect();
    while let Some((index, parent, depth)) = stack.pop() {
        let Some(node) = document.nodes.get(index).filter(|_| depth < 64) else {
            return malformed(format!("node {index}"));
        };
        let world = multiply(&parent, &local_matrix(node));
        if let Some(mesh_index) = node.mesh {
            let Some(mesh) = document.meshes.get(mesh_index) else {
                return malformed(format!("mesh {mesh_index}"));
            };
            for primitive in mesh.primitives.iter().filter(|p| p.mode.unwrap_or(4) == 4) {
                let Some(&position_index) = primitive.attributes.get("POSITION") else {
                    continue;
                };
                let positions: Vec<[f32; 3]> = reader
                    .vectors(position_index)?
                    .into_iter()
                    .map(|v| {
                        convert(
                            transform_point(&world, [v[0], v[1], v[2]]),
                            unit.millimeters(),
                            up,
                        )
                    })
                    .collect();
                let mut indices = match primitive.indices {
                    Some(i) => reader.scalars(i)?,
                    None => (0..positions.len() as u32).collect(),
                };
                indices.truncate(indices.len() - indices.len() % 3);
                if indices.iter().any(|&i| i as usize >= positions.len()) {
                    return malformed("an index past the last vertex");
                }
                if determinant(&world) < 0.0 {
                    for t in indices.as_chunks_mut::<3>().0 {
                        t.swap(1, 2);
                    }
                }
                triangles += (indices.len() / 3) as u64;
                check(triangles, options)?;
                let normals = match primitive.attributes.get("NORMAL") {
                    Some(&i) => Some(
                        reader
                            .vectors(i)?
                            .into_iter()
                            .map(|n| {
                                convert_normal(
                                    normalize(transform_direction(&world, [n[0], n[1], n[2]])),
                                    up,
                                )
                            })
                            .collect::<Vec<_>>(),
                    ),
                    None => None,
                };
                let colors = match primitive.attributes.get("COLOR_0") {
                    Some(&i) => Some(reader.vectors(i)?),
                    None => None,
                };
                let color = primitive
                    .material
                    .and_then(|m| document.materials.get(m))
                    .and_then(|m| m.pbr.as_ref())
                    .and_then(|p| p.base_color_factor.as_ref())
                    .and_then(|f| <[f32; 4]>::try_from(f.as_slice()).ok());
                parts.push(Part {
                    name: node.name.clone().or_else(|| mesh.name.clone()),
                    normals: normals.filter(|n| n.len() == positions.len()),
                    colors: colors.filter(|c| c.len() == positions.len()),
                    positions,
                    indices,
                    color,
                    build_item: None,
                });
            }
        }
        for &child in node.children.iter().rev() {
            stack.push((child, world, depth + 1));
        }
    }
    Ok(Mesh {
        parts,
        source_unit: unit,
        format: Format::Gltf,
        reduced_from: None,
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(value) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(value);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
