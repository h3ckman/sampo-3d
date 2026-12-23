// SPDX-License-Identifier: MPL-2.0
//! 3MF: the core specification (the model's unit, meshes, components, build items and their
//! transforms), base materials and colour groups, and the Production extension's `p:path`
//! references to objects in other model parts. Z up; the unit comes from the model unless the
//! options override it. Each part carries its build item's index and transform; the item's
//! transform is applied to the positions unless the options say not to.
use std::collections::HashMap;
use std::io::{Cursor, Read};

use quick_xml::XmlVersion;
use quick_xml::events::Event;

use crate::{
    BuildItem, Format, Mesh, Part, ReadOptions, Result, Unit, check, face_normal, linear_from_srgb,
    malformed,
};

/// A small XML tree with namespace prefixes dropped from names.
struct Node {
    name: String,
    attributes: HashMap<String, String>,
    children: Vec<Node>,
}

impl Node {
    fn descendants<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) {
        for child in &self.children {
            if child.name == name {
                out.push(child);
            }
            child.descendants(name, out);
        }
    }

    fn all(&self, name: &str) -> Vec<&Node> {
        let mut out = Vec::new();
        self.descendants(name, &mut out);
        out
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

fn parse_xml(bytes: &[u8]) -> Result<Node> {
    // quick-xml reads UTF-8 only and rejects a part with any other byte. Some exporters write
    // Latin-1 names and metadata, which Sampo3D has always opened: decode once, with U+FFFD
    // in place of bytes that aren't UTF-8, so the geometry still reads.
    let text = String::from_utf8_lossy(bytes);
    let mut reader = quick_xml::Reader::from_str(&text);
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    // Attribute values are normalized as the document's XML version says (1.0 when undeclared).
    let mut version = XmlVersion::Implicit1_0;
    loop {
        let event = reader
            .read_event()
            .map_err(|e| crate::FormatError::Malformed(format!("XML: {e}")))?;
        match event {
            Event::Start(ref start) | Event::Empty(ref start) => {
                let mut attributes = HashMap::new();
                for attribute in start.attributes().flatten() {
                    let value = attribute
                        .normalized_value(version)
                        .map(|v| v.into_owned())
                        .unwrap_or_default();
                    attributes.insert(local(attribute.key.as_ref()), value);
                }
                let node = Node {
                    name: local(start.name().as_ref()),
                    attributes,
                    children: Vec::new(),
                };
                if matches!(event, Event::Empty(_)) {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(node),
                        None => root = Some(node),
                    }
                } else {
                    stack.push(node);
                }
            }
            Event::End(_) => {
                let Some(node) = stack.pop() else {
                    return malformed("XML: an unmatched end tag");
                };
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            // The declaration only gives the version; one quick-xml can't read (`encoding`
            // first, no version, a version other than 1.0 or 1.1) means 1.0, as no declaration
            // does, so it never rejects a file.
            Event::Decl(ref declaration) => {
                version = declaration.xml_version().unwrap_or(XmlVersion::Implicit1_0);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    root.map_or_else(|| malformed("XML: no root element"), Ok)
}

/// A 3MF affine transform (row vectors: p′ = p · M).
#[derive(Clone, Copy)]
struct Transform([f32; 12]);

impl Transform {
    const IDENTITY: Transform =
        Transform([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);

    fn parse(text: Option<&str>) -> Result<Transform> {
        let Some(text) = text else {
            return Ok(Transform::IDENTITY);
        };
        let values: Vec<f32> = text
            .split_ascii_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        let Ok(m) = <[f32; 12]>::try_from(values) else {
            return malformed("a transform without 12 numbers");
        };
        Ok(Transform(m))
    }

    fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let m = &self.0;
        [
            p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
            p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
            p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
        ]
    }

    /// `self`, then `outer`.
    fn then(&self, outer: &Transform) -> Transform {
        let mut result = [0.0f32; 12];
        for row in 0..4 {
            for column in 0..3 {
                let mut value = if row == 3 { outer.0[9 + column] } else { 0.0 };
                for k in 0..3 {
                    value += self.0[row * 3 + k] * outer.0[k * 3 + column];
                }
                result[row * 3 + column] = value;
            }
        }
        Transform(result)
    }

    fn flips_winding(&self) -> bool {
        let m = &self.0;
        let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
            + m[2] * (m[3] * m[7] - m[4] * m[6]);
        det < 0.0
    }
}

struct Component {
    object: String,
    path: Option<String>,
    transform: Transform,
}

#[derive(Default)]
struct Object {
    name: Option<String>,
    vertices: Vec<[f32; 3]>,
    triangles: Vec<([usize; 3], Option<[f32; 4]>)>,
    components: Vec<Component>,
    color: Option<[f32; 4]>,
}

struct Model {
    unit: Unit,
    objects: HashMap<String, Object>,
    /// Each build item, with its transform as written, in `f64`, for [`BuildItem`].
    items: Vec<(Component, [f64; 12])>,
}

/// A build item's twelve numbers as written, in `f64`; identity when there's none. Read once:
/// the `f32` transform the positions use is made from these.
fn exact_transform(text: Option<&str>) -> Result<[f64; 12]> {
    let Some(text) = text else {
        return Ok([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    };
    let values: Vec<f64> = text
        .split_ascii_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let Ok(m) = <[f64; 12]>::try_from(values) else {
        return malformed("a transform without 12 numbers");
    };
    // Finite in f64 and in the f32 the positions are moved in.
    if !m.iter().all(|&x| x.is_finite() && (x as f32).is_finite()) {
        return malformed(NOT_FINITE);
    }
    Ok(m)
}

/// The reason both readers give for an item transform with inf, NaN or a number past `f64`.
const NOT_FINITE: &str = "a build item's transform isn't finite";

/// `#RRGGBB` or `#RRGGBBAA` (sRGB) as linear RGBA.
fn color(text: Option<&str>) -> Option<[f32; 4]> {
    let hex = text?.strip_prefix('#')?;
    if hex.len() != 6 && hex.len() != 8 {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    let alpha = hex.len() == 8;
    let byte = |shift: u32| ((value >> shift) & 0xFF) as f32 / 255.0;
    let (r, g, b, a) = if alpha {
        (byte(24), byte(16), byte(8), byte(0))
    } else {
        (byte(16), byte(8), byte(0), 1.0)
    };
    Some([
        linear_from_srgb(r),
        linear_from_srgb(g),
        linear_from_srgb(b),
        a,
    ])
}

fn parse_model(tree: &Node) -> Result<Model> {
    if tree.name != "model" {
        return malformed("no <model> element");
    }
    let unit = match tree.attr("unit").unwrap_or("millimeter") {
        "micron" => Unit::Micrometers,
        "centimeter" => Unit::Centimeters,
        "inch" => Unit::Inches,
        "foot" => Unit::Feet,
        "meter" => Unit::Meters,
        _ => Unit::Millimeters,
    };
    let grey = [0.8, 0.8, 0.8, 1.0];
    let mut palettes: HashMap<String, Vec<[f32; 4]>> = HashMap::new();
    for group in tree.all("basematerials") {
        let colors = group
            .children
            .iter()
            .filter(|c| c.name == "base")
            .map(|c| color(c.attr("displaycolor")).unwrap_or(grey));
        palettes.insert(group.attr("id").unwrap_or("").into(), colors.collect());
    }
    for group in tree.all("colorgroup") {
        let colors = group
            .children
            .iter()
            .filter(|c| c.name == "color")
            .map(|c| color(c.attr("color")).unwrap_or(grey));
        palettes.insert(group.attr("id").unwrap_or("").into(), colors.collect());
    }
    let mut objects = HashMap::new();
    for element in tree.all("object") {
        let Some(id) = element.attr("id") else {
            continue;
        };
        let mut object = Object {
            name: element.attr("name").map(String::from),
            ..Object::default()
        };
        let pid = element.attr("pid");
        let pindex: usize = element
            .attr("pindex")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        object.color = pid
            .and_then(|p| palettes.get(p))
            .and_then(|p| p.get(pindex))
            .copied();
        if let Some(mesh) = element.children.iter().find(|c| c.name == "mesh") {
            for vertex in mesh.all("vertex") {
                let coordinate = |n| vertex.attr(n).and_then(|v| v.parse::<f32>().ok());
                let (Some(x), Some(y), Some(z)) =
                    (coordinate("x"), coordinate("y"), coordinate("z"))
                else {
                    return malformed("a vertex without x, y and z");
                };
                object.vertices.push([x, y, z]);
            }
            for triangle in mesh.all("triangle") {
                let corner = |n| triangle.attr(n).and_then(|v| v.parse::<usize>().ok());
                let (Some(a), Some(b), Some(c)) = (corner("v1"), corner("v2"), corner("v3")) else {
                    return malformed("a triangle without v1, v2 and v3");
                };
                let tint = triangle
                    .attr("p1")
                    .and_then(|p| p.parse::<usize>().ok())
                    .and_then(|p1| {
                        palettes
                            .get(triangle.attr("pid").or(pid).unwrap_or(""))
                            .and_then(|p| p.get(p1))
                            .copied()
                    });
                object.triangles.push(([a, b, c], tint));
            }
        }
        for component in element.all("component") {
            let Some(target) = component.attr("objectid") else {
                continue;
            };
            object.components.push(Component {
                object: target.into(),
                path: component.attr("path").map(String::from),
                transform: Transform::parse(component.attr("transform"))?,
            });
        }
        objects.insert(id.to_string(), object);
    }
    let mut items = Vec::new();
    for item in tree.all("item") {
        let Some(target) = item.attr("objectid") else {
            continue;
        };
        let exact = exact_transform(item.attr("transform"))?;
        items.push((
            Component {
                object: target.into(),
                path: item.attr("path").map(String::from),
                transform: Transform(exact.map(|x| x as f32)),
            },
            exact,
        ));
    }
    Ok(Model {
        unit,
        objects,
        items,
    })
}

struct Package {
    archive: zip::ZipArchive<Cursor<Vec<u8>>>,
    models: HashMap<String, Model>,
    /// The most bytes one part may inflate to: the sizes in a ZIP header can't be trusted.
    limit: u64,
}

impl Package {
    fn file(&mut self, path: &str) -> Result<Option<Vec<u8>>> {
        let name = path.trim_start_matches('/');
        let found = (0..self.archive.len()).find(|&i| {
            self.archive
                .name_for_index(i)
                .and_then(|n| n.ok())
                .is_some_and(|n| n == name || n.eq_ignore_ascii_case(name))
        });
        let Some(index) = found else { return Ok(None) };
        let entry = self
            .archive
            .by_index(index)
            .map_err(|e| crate::FormatError::Malformed(format!("ZIP: {e}")))?;
        if entry.size() > self.limit {
            return malformed(format!("a part of {} bytes", entry.size()));
        }
        let mut bytes = Vec::new();
        entry
            .take(self.limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| crate::FormatError::Malformed(format!("ZIP: {e}")))?;
        if bytes.len() as u64 > self.limit {
            return malformed("a part larger than its header says");
        }
        Ok(Some(bytes))
    }

    fn model(&mut self, path: &str) -> Result<&Model> {
        let key = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        if !self.models.contains_key(&key) {
            let Some(bytes) = self.file(&key)? else {
                return malformed(format!("no model part at {key}"));
            };
            let model = parse_model(&parse_xml(&bytes)?)?;
            self.models.insert(key.clone(), model);
        }
        Ok(&self.models[&key])
    }
}

pub fn read(data: &[u8], options: &ReadOptions) -> Result<Mesh> {
    let archive = zip::ZipArchive::new(Cursor::new(data.to_vec()))
        .map_err(|e| crate::FormatError::Malformed(format!("ZIP: {e}")))?;
    let mut package = Package {
        archive,
        models: HashMap::new(),
        // About 200 bytes of XML per triangle, and never less than 64 MiB.
        limit: options.maximum_triangles.saturating_mul(200).max(64 << 20),
    };
    let mut root = "/3D/3dmodel.model".to_string();
    if let Some(rels) = package.file("_rels/.rels")? {
        let tree = parse_xml(&rels)?;
        if let Some(target) = tree
            .all("Relationship")
            .into_iter()
            .find(|r| r.attr("Type").unwrap_or("").ends_with("/3dmodel"))
            .and_then(|r| r.attr("Target"))
        {
            root = target.to_string();
        }
    }
    let main_unit = package.model(&root)?.unit;
    let unit = options.unit.unwrap_or(main_unit);
    let items: Vec<(String, Option<String>, Transform, [f64; 12])> = package
        .model(&root)?
        .items
        .iter()
        .map(|(i, exact)| (i.object.clone(), i.path.clone(), i.transform, *exact))
        .collect();
    let mut emitter = Emitter {
        package,
        scale: unit.millimeters(),
        options,
        parts: Vec::new(),
        triangles: 0,
        item: None,
    };
    let mm = unit.millimeters_f64();
    for (index, (object, path, transform, exact)) in items.into_iter().enumerate() {
        let mut placed = exact;
        for t in &mut placed[9..] {
            *t *= mm;
        }
        // Scaled to millimeters, still finite in the f32 the positions are moved in.
        if !placed
            .iter()
            .all(|&x| x.is_finite() && (x as f32).is_finite())
        {
            return malformed(NOT_FINITE);
        }
        emitter.item = Some(BuildItem {
            index,
            transform: placed,
        });
        let applied = if options.apply_build_transforms {
            transform
        } else {
            Transform::IDENTITY
        };
        emitter.emit(&object, path.as_deref().unwrap_or(&root), applied, 0, None)?;
    }
    Ok(Mesh {
        parts: emitter.parts,
        source_unit: unit,
        format: Format::ThreeMf,
        reduced_from: None,
    })
}

struct Emitter<'a> {
    package: Package,
    scale: f32,
    options: &'a ReadOptions,
    parts: Vec<Part>,
    triangles: u64,
    /// The build item being emitted.
    item: Option<BuildItem>,
}

impl Emitter<'_> {
    fn emit(
        &mut self,
        id: &str,
        path: &str,
        transform: Transform,
        depth: usize,
        name: Option<String>,
    ) -> Result<()> {
        if depth >= 32 {
            return malformed("components nested too deeply");
        }
        let model = self.package.model(path)?;
        let Some(object) = model.objects.get(id) else {
            return malformed(format!("no object {id}"));
        };
        let components: Vec<(String, Option<String>, Transform)> = object
            .components
            .iter()
            .map(|c| (c.object.clone(), c.path.clone(), c.transform))
            .collect();
        let name = name.or_else(|| object.name.clone());
        let flips = transform.flips_winding();
        let mut part = None;
        if !object.triangles.is_empty() {
            let has_colors = object
                .triangles
                .iter()
                .any(|(_, c)| c.is_some() && *c != object.color);
            let mut positions = Vec::with_capacity(object.triangles.len() * 3);
            let mut normals = Vec::with_capacity(object.triangles.len() * 3);
            let mut colors = Vec::new();
            for (corners, tint) in &object.triangles {
                let mut corners = *corners;
                if flips {
                    corners.swap(1, 2);
                }
                if corners.iter().any(|&c| c >= object.vertices.len()) {
                    return malformed("a triangle index past the last vertex");
                }
                let p = corners.map(|c| {
                    let q = transform.apply(object.vertices[c]);
                    [q[0] * self.scale, q[1] * self.scale, q[2] * self.scale]
                });
                let n = face_normal(p[0], p[1], p[2]);
                positions.extend_from_slice(&p);
                normals.extend_from_slice(&[n, n, n]);
                if has_colors {
                    let c = tint.or(object.color).unwrap_or([1.0; 4]);
                    colors.extend_from_slice(&[c, c, c]);
                }
            }
            part = Some((
                Part {
                    name: name.clone(),
                    indices: (0..positions.len() as u32).collect(),
                    positions,
                    normals: Some(normals),
                    colors: has_colors.then_some(colors),
                    color: if has_colors { None } else { object.color },
                    build_item: self.item,
                },
                object.triangles.len() as u64,
            ));
        }
        for (child, child_path, child_transform) in components {
            let inner = child_path.unwrap_or_else(|| path.to_string());
            self.emit(
                &child,
                &inner,
                child_transform.then(&transform),
                depth + 1,
                name.clone(),
            )?;
        }
        if let Some((part, count)) = part {
            self.triangles += count;
            check(self.triangles, self.options)?;
            self.parts.push(part);
        }
        Ok(())
    }
}
