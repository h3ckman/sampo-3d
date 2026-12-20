// SPDX-License-Identifier: MPL-2.0
//! The manifest (format 2 of forge `spec/generator.schema.json`): a generator's metadata and its
//! settings as a JSON Schema 2020-12 object, generated from the code.

use serde_json::{Map, Value, json};

use crate::context::Context;
use crate::settings::{MAX_SETTINGS, SettingSpec, SettingType, resolve};

/// The manifest standard's own version.
pub const FORMAT: u32 = 2;

/// A form group, in order; an advanced group collapses under More.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
    pub advanced: bool,
}

/// A part the generator makes; `title` may name settings in braces (`{text} Keychain`).
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: &'static str,
    pub title: &'static str,
}

/// A shipped preset: a title and the values it sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub id: &'static str,
    pub title: &'static str,
    pub values: Value,
}

/// A generator's metadata, from `#[generator(...)]`.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratorInfo {
    pub id: &'static str,
    /// Rises whenever the same values would make a different mesh.
    pub version: u32,
    /// The lowest core that builds it.
    pub core: &'static str,
    pub title: &'static str,
    pub summary: Option<&'static str>,
    pub category: &'static str,
    pub keywords: Vec<&'static str>,
    pub groups: Vec<Group>,
    pub outputs: Vec<Output>,
    /// `printing`'s keys and values, such as `orientation: flat`.
    pub printing: Vec<(&'static str, &'static str)>,
    pub presets: Vec<Preset>,
}

/// One setting's schema.
pub fn setting_schema(spec: &SettingSpec) -> Value {
    let mut s = Map::new();
    match &spec.value_type {
        SettingType::Enum(_) => {
            let options = spec.options();
            s.insert(
                "enum".into(),
                options.iter().map(|o| o.value).collect::<Vec<_>>().into(),
            );
            s.insert(
                "x-enum-titles".into(),
                options.iter().map(|o| o.title).collect::<Vec<_>>().into(),
            );
        }
        other => {
            s.insert("type".into(), other.name().into());
        }
    }
    s.insert("title".into(), spec.title.into());
    if let Some(d) = spec.description {
        s.insert("description".into(), d.into());
    }
    if let Some(d) = &spec.default {
        s.insert("default".into(), d.clone());
    }
    let integer = matches!(spec.value_type, SettingType::Integer { .. });
    let number = |v: f64| -> Value {
        if integer && v.fract() == 0.0 && v.abs() < 9.0e15 {
            Value::from(v as i64)
        } else {
            Value::from(v)
        }
    };
    let (minimum, maximum) = spec.effective_range();
    if let Some(m) = minimum {
        s.insert("minimum".into(), number(m));
    }
    if let Some(m) = maximum {
        s.insert("maximum".into(), number(m));
    }
    if let Some(m) = spec.step {
        s.insert("multipleOf".into(), number(m));
    }
    if spec.value_type == SettingType::String {
        if let Some(m) = spec.min_length {
            s.insert("minLength".into(), m.into());
        }
        s.insert("maxLength".into(), spec.effective_max_length().into());
    }
    let mut extension = |key: &str, value: Option<Value>| {
        if let Some(v) = value {
            s.insert(key.into(), v);
        }
    };
    extension("x-unit", spec.unit.map(Value::from));
    extension("x-group", spec.group.map(Value::from));
    extension("x-kind", spec.kind.map(Value::from));
    extension(
        "x-visible-when",
        spec.visible_when.as_ref().map(|v| v.schema()),
    );
    extension(
        "x-default-from",
        spec.default_from.map(|k| k.as_str().into()),
    );
    extension("x-advanced", spec.advanced.then_some(Value::Bool(true)));
    Value::Object(s)
}

/// The settings as one JSON Schema object. Unknown keys are refused
/// (`additionalProperties: false`), as the validation refuses them.
pub fn settings_schema(specs: &[SettingSpec]) -> Value {
    let mut properties = Map::new();
    for spec in specs {
        properties.insert(spec.id.to_owned(), setting_schema(spec));
    }
    let required: Vec<&str> = specs
        .iter()
        .filter(|s| s.is_required())
        .map(|s| s.id)
        .collect();
    let mut schema = Map::new();
    schema.insert("type".into(), "object".into());
    if !required.is_empty() {
        schema.insert("required".into(), required.into());
    }
    schema.insert("properties".into(), Value::Object(properties));
    schema.insert("additionalProperties".into(), false.into());
    Value::Object(schema)
}

/// The whole manifest.
pub fn manifest(info: &GeneratorInfo, specs: &[SettingSpec]) -> Value {
    let mut m = Map::new();
    m.insert("format".into(), FORMAT.into());
    m.insert("id".into(), info.id.into());
    m.insert("version".into(), info.version.into());
    m.insert("core".into(), info.core.into());
    m.insert("title".into(), info.title.into());
    if let Some(s) = info.summary {
        m.insert("summary".into(), s.into());
    }
    m.insert("category".into(), info.category.into());
    m.insert("keywords".into(), info.keywords.clone().into());
    m.insert("settings".into(), settings_schema(specs));
    let groups: Vec<Value> = info
        .groups
        .iter()
        .map(|g| {
            let mut v = json!({ "id": g.id, "title": g.title });
            if g.advanced {
                v["advanced"] = true.into();
            }
            v
        })
        .collect();
    m.insert("form".into(), json!({ "groups": groups }));
    m.insert(
        "outputs".into(),
        info.outputs
            .iter()
            .map(|o| json!({ "id": o.id, "title": o.title }))
            .collect::<Vec<_>>()
            .into(),
    );
    if !info.printing.is_empty() {
        let printing: Map<String, Value> = info
            .printing
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Value::from(*v)))
            .collect();
        m.insert("printing".into(), Value::Object(printing));
    }
    if !info.presets.is_empty() {
        m.insert(
            "presets".into(),
            info.presets
                .iter()
                .map(|p| json!({ "id": p.id, "title": p.title, "values": p.values }))
                .collect::<Vec<_>>()
                .into(),
        );
    }
    Value::Object(m)
}

/// JSON as committed manifests write it: two-space indents, keys sorted, a trailing newline.
/// The order doesn't depend on serde_json's `preserve_order` feature.
pub fn to_canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, 0);
    out.push('\n');
    out
}

fn write_value(out: &mut String, value: &Value, depth: usize) {
    let indent = |out: &mut String, depth: usize| out.push_str(&"  ".repeat(depth));
    match value {
        Value::Array(items) if !items.is_empty() => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                indent(out, depth + 1);
                write_value(out, item, depth + 1);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            indent(out, depth);
            out.push(']');
        }
        Value::Object(map) if !map.is_empty() => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str("{\n");
            for (i, key) in keys.iter().enumerate() {
                indent(out, depth + 1);
                out.push_str(&Value::from(key.as_str()).to_string());
                out.push_str(": ");
                write_value(out, &map[key.as_str()], depth + 1);
                out.push_str(if i + 1 < keys.len() { ",\n" } else { "\n" });
            }
            indent(out, depth);
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// What's wrong with a generator's description that the derive can't see at compile time:
/// defaults that fail their own checks, `visible_when` values its setting can't take, presets
/// with unknown or invalid values, duplicate ids. Empty when it's sound; tests call it for every
/// registered generator.
pub fn lint(info: &GeneratorInfo, specs: &[SettingSpec]) -> Vec<String> {
    let mut problems = Vec::new();
    let id = info.id;
    if !is_kebab(id) {
        problems.push(format!(
            "{id}: the id isn't lowercase words joined by hyphens"
        ));
    }
    if specs.len() > MAX_SETTINGS {
        problems.push(format!("{id}: more than {MAX_SETTINGS} settings"));
    }
    if info.summary.is_none_or(str::is_empty) {
        problems.push(format!("{id}: no summary"));
    }
    if info.outputs.is_empty() {
        problems.push(format!("{id}: no outputs"));
    }
    for (i, spec) in specs.iter().enumerate() {
        if specs[..i].iter().any(|s| s.id == spec.id) {
            problems.push(format!("{id}.{}: two settings share the id", spec.id));
        }
        if let Some(d) = &spec.default {
            for f in spec.validate(d) {
                problems.push(format!("{id}.{}: the default fails {}", spec.id, f.key));
            }
        }
        if spec.default_from.is_some() && spec.default.is_none() {
            problems.push(format!(
                "{id}.{}: default_from needs a default for when there's no printer",
                spec.id
            ));
        }
        if !spec.value_type.is_numeric()
            && (spec.minimum.is_some() || spec.maximum.is_some() || spec.step.is_some())
        {
            problems.push(format!("{id}.{}: range or step on a non-number", spec.id));
        }
        if spec.value_type != SettingType::String
            && (spec.min_length.is_some() || spec.max_length.is_some())
        {
            problems.push(format!("{id}.{}: length on a non-string", spec.id));
        }
        if let Some(group) = spec.group {
            if !info.groups.iter().any(|g| g.id == group) {
                problems.push(format!("{id}.{}: no group {group}", spec.id));
            }
        }
        if let SettingType::Enum(options) = &spec.value_type {
            if spec
                .enum_titles
                .as_ref()
                .is_some_and(|t| t.len() != options.len())
            {
                problems.push(format!(
                    "{id}.{}: enum_titles doesn't match the options",
                    spec.id
                ));
            }
        }
        if let Some(when) = &spec.visible_when {
            match specs.iter().find(|s| s.id == when.setting()) {
                None => problems.push(format!(
                    "{id}.{}: visible_when names no setting {}",
                    spec.id,
                    when.setting()
                )),
                Some(target) => {
                    let value = match when {
                        crate::settings::VisibleWhen::Equals(_, v)
                        | crate::settings::VisibleWhen::NotEquals(_, v) => v.clone(),
                        crate::settings::VisibleWhen::IsTrue(_) => Value::Bool(true),
                    };
                    let type_ok = match (&target.value_type, &value) {
                        (SettingType::Enum(o), Value::String(s)) => o.iter().any(|o| o.value == s),
                        (
                            SettingType::Number { .. } | SettingType::Integer { .. },
                            Value::Number(_),
                        ) => true,
                        (SettingType::Boolean, Value::Bool(_)) => true,
                        (SettingType::String, Value::String(_)) => true,
                        _ => false,
                    };
                    if !type_ok {
                        problems.push(format!(
                            "{id}.{}: visible_when's value {value} isn't one {} takes",
                            spec.id, target.id
                        ));
                    }
                }
            }
        }
    }
    for (i, preset) in info.presets.iter().enumerate() {
        if info.presets[..i].iter().any(|p| p.id == preset.id) {
            problems.push(format!("{id}: two presets named {}", preset.id));
        }
        if !preset.values.is_object() {
            problems.push(format!(
                "{id}: preset {}'s values aren't an object",
                preset.id
            ));
            continue;
        }
        if let Err(findings) = resolve(specs, &preset.values, &Context::default()) {
            for f in findings {
                problems.push(format!(
                    "{id}: preset {} fails {} on {:?}",
                    preset.id, f.key, f.settings
                ));
            }
        }
    }
    problems
}

fn is_kebab(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
