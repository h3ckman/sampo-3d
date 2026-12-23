// SPDX-License-Identifier: MPL-2.0
//! PLY, ASCII or binary in either byte order: the `vertex` element (`x y z`, optional
//! `nx ny nz`, `red green blue [alpha]`) and the `face` element's index list (polygons fanned);
//! other elements are skipped. Millimetres and Z up unless the options say otherwise.
use std::collections::HashMap;

use crate::{
    Format, Mesh, Part, ReadOptions, Result, Unit, UpAxis, check, convert, convert_normal,
    linear_from_srgb, malformed, normalize,
};

#[derive(Clone, Copy, PartialEq)]
enum Encoding {
    Ascii,
    Little,
    Big,
}

struct Property {
    name: String,
    kind: String,
    count_kind: Option<String>,
}

struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

struct Source<'a> {
    data: &'a [u8],
    offset: usize,
    encoding: Encoding,
}

impl Source<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let Some(end) = self.offset.checked_add(N).filter(|&e| e <= self.data.len()) else {
            return malformed("unexpected end of file");
        };
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.offset..end]);
        if self.encoding == Encoding::Big {
            out.reverse();
        }
        self.offset = end;
        Ok(out)
    }

    fn number(&mut self, kind: &str) -> Result<f64> {
        if self.encoding == Encoding::Ascii {
            return self.token();
        }
        Ok(match kind {
            "char" | "int8" => i8::from_le_bytes(self.bytes()?) as f64,
            "uchar" | "uint8" => u8::from_le_bytes(self.bytes()?) as f64,
            "short" | "int16" => i16::from_le_bytes(self.bytes()?) as f64,
            "ushort" | "uint16" => u16::from_le_bytes(self.bytes()?) as f64,
            "int" | "int32" => i32::from_le_bytes(self.bytes()?) as f64,
            "uint" | "uint32" => u32::from_le_bytes(self.bytes()?) as f64,
            "float" | "float32" => f32::from_le_bytes(self.bytes()?) as f64,
            "double" | "float64" => f64::from_le_bytes(self.bytes()?),
            _ => return malformed(format!("property type {kind}")),
        })
    }

    fn token(&mut self) -> Result<f64> {
        while self.offset < self.data.len() && self.data[self.offset].is_ascii_whitespace() {
            self.offset += 1;
        }
        let start = self.offset;
        while self.offset < self.data.len() && !self.data[self.offset].is_ascii_whitespace() {
            self.offset += 1;
        }
        std::str::from_utf8(&self.data[start..self.offset])
            .ok()
            .and_then(|t| t.parse::<f64>().ok())
            .map_or_else(|| malformed("a missing or bad number"), Ok)
    }
}

fn find(needle: &[u8], haystack: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub fn read(data: &[u8], options: &ReadOptions) -> Result<Mesh> {
    if !data.starts_with(b"ply") {
        return malformed("no \"ply\" header");
    }
    let Some(header_end) = find(b"end_header", data) else {
        return malformed("no end_header");
    };
    let mut body = header_end + "end_header".len();
    while body < data.len() && data[body] == b'\r' {
        body += 1;
    }
    if body < data.len() && data[body] == b'\n' {
        body += 1;
    }

    let mut encoding = Encoding::Ascii;
    let mut elements: Vec<Element> = Vec::new();
    for line in String::from_utf8_lossy(&data[..header_end]).lines() {
        let fields: Vec<&str> = line.split_ascii_whitespace().collect();
        match fields.first().copied() {
            Some("format") => {
                encoding = match fields.get(1).copied() {
                    Some("ascii") => Encoding::Ascii,
                    Some("binary_little_endian") => Encoding::Little,
                    Some("binary_big_endian") => Encoding::Big,
                    other => return malformed(format!("format {}", other.unwrap_or(""))),
                }
            }
            Some("element") => {
                let Some(count) = fields.get(2).and_then(|c| c.parse::<usize>().ok()) else {
                    return malformed("element line");
                };
                elements.push(Element {
                    name: fields[1].to_string(),
                    count,
                    properties: Vec::new(),
                });
            }
            Some("property") => {
                let Some(element) = elements.last_mut() else {
                    return malformed("a property before any element");
                };
                if fields.len() >= 5 && fields[1] == "list" {
                    element.properties.push(Property {
                        name: fields[4].into(),
                        kind: fields[3].into(),
                        count_kind: Some(fields[2].into()),
                    });
                } else if fields.len() >= 3 {
                    element.properties.push(Property {
                        name: fields[2].into(),
                        kind: fields[1].into(),
                        count_kind: None,
                    });
                }
            }
            _ => {}
        }
    }

    let unit = options.unit.unwrap_or(Unit::Millimeters);
    let up = options.up_axis.unwrap_or(UpAxis::Z);
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut source = Source {
        data,
        offset: body,
        encoding,
    };

    for element in &elements {
        let has = |n: &str| element.properties.iter().any(|p| p.name == n);
        let has_normals = has("nx") && has("ny") && has("nz");
        let has_colors = has("red") && has("green") && has("blue");
        let color_max = if element
            .properties
            .iter()
            .any(|p| p.name == "red" && p.kind.contains("float"))
        {
            1.0
        } else {
            255.0
        };
        // Every element with properties takes at least a byte, so a count beyond the bytes left
        // is a lie; elements without properties carry nothing to read.
        if element.properties.is_empty() {
            continue;
        }
        if element.count > data.len().saturating_sub(source.offset) {
            return malformed(format!(
                "{} {} elements in {} bytes",
                element.count,
                element.name,
                data.len()
            ));
        }
        for _ in 0..element.count {
            let mut values: HashMap<&str, f64> = HashMap::new();
            let mut list: Vec<f64> = Vec::new();
            for property in &element.properties {
                if let Some(count_kind) = &property.count_kind {
                    let count = source.number(count_kind)?;
                    if !(0.0..1_000_000.0).contains(&count) {
                        return malformed(format!("a list of {count}"));
                    }
                    let mut items = Vec::with_capacity(count as usize);
                    for _ in 0..count as usize {
                        items.push(source.number(&property.kind)?);
                    }
                    if property.name == "vertex_indices" || property.name == "vertex_index" {
                        list = items;
                    }
                } else {
                    values.insert(property.name.as_str(), source.number(&property.kind)?);
                }
            }
            match element.name.as_str() {
                "vertex" => {
                    let (Some(x), Some(y), Some(z)) =
                        (values.get("x"), values.get("y"), values.get("z"))
                    else {
                        return malformed("a vertex without x, y and z");
                    };
                    positions.push(convert(
                        [*x as f32, *y as f32, *z as f32],
                        unit.millimeters(),
                        up,
                    ));
                    if has_normals {
                        let n = [
                            values["nx"] as f32,
                            values["ny"] as f32,
                            values["nz"] as f32,
                        ];
                        normals.push(convert_normal(normalize(n), up));
                    }
                    if has_colors {
                        let channel = |n: &str| {
                            (values.get(n).copied().unwrap_or(color_max) / color_max) as f32
                        };
                        colors.push([
                            linear_from_srgb(channel("red")),
                            linear_from_srgb(channel("green")),
                            linear_from_srgb(channel("blue")),
                            channel("alpha"),
                        ]);
                    }
                }
                "face" if list.len() >= 3 => {
                    let corners: Vec<u32> = list
                        .iter()
                        .map(|&v| v.clamp(0.0, u32::MAX as f64) as u32)
                        .collect();
                    for k in 1..corners.len() - 1 {
                        indices.extend_from_slice(&[corners[0], corners[k], corners[k + 1]]);
                    }
                    check((indices.len() / 3) as u64, options)?;
                }
                _ => {}
            }
        }
    }
    if indices.iter().any(|&i| i as usize >= positions.len()) {
        return malformed("a face index past the last vertex");
    }
    let part = Part {
        name: None,
        positions,
        normals: (!normals.is_empty()).then_some(normals),
        colors: (!colors.is_empty()).then_some(colors),
        indices,
        color: None,
        build_item: None,
    };
    Ok(Mesh {
        parts: vec![part],
        source_unit: unit,
        format: Format::Ply,
        reduced_from: None,
    })
}
