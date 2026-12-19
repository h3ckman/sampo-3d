// SPDX-License-Identifier: MPL-2.0
//! Settings: what `#[derive(Generator)]` describes for each field, and the validation that turns
//! a JSON values object into checked values or error findings.

use serde_json::{Map, Value};

use crate::context::{Context, ContextKey};
use crate::finding::Finding;

/// The longest string a setting takes, whatever its own `length` says.
pub const MAX_STRING_LENGTH: u32 = 200;
/// The most settings a generator has.
pub const MAX_SETTINGS: usize = 48;

/// One choice of an enum setting.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumOption {
    /// The value in the values object.
    pub value: &'static str,
    /// What the form shows (`x-enum-titles`).
    pub title: &'static str,
}

/// A setting's JSON type.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingType {
    /// A number, within the field type's own limits when it has them (`f32`).
    Number {
        min: Option<f64>,
        max: Option<f64>,
    },
    /// A whole number, within the field type's own limits.
    Integer {
        min: f64,
        max: f64,
    },
    Boolean,
    String,
    Enum(Vec<EnumOption>),
}

impl SettingType {
    /// The name findings use for `expected`.
    pub fn name(&self) -> &'static str {
        match self {
            SettingType::Number { .. } => "number",
            SettingType::Integer { .. } => "integer",
            SettingType::Boolean => "boolean",
            SettingType::String => "string",
            SettingType::Enum(_) => "enum",
        }
    }

    /// The field type's own lowest and highest values.
    pub fn limits(&self) -> (Option<f64>, Option<f64>) {
        match *self {
            SettingType::Number { min, max } => (min, max),
            SettingType::Integer { min, max } => (Some(min), Some(max)),
            _ => (None, None),
        }
    }

    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            SettingType::Number { .. } | SettingType::Integer { .. }
        )
    }
}

/// A Rust type a setting field can have. Implemented for `f64`, `f32`, the integers, `bool`,
/// `String`, and enums with `#[derive(SettingEnum)]`.
pub trait SettingValue: Sized {
    fn setting_type() -> SettingType;
    /// The value from JSON already checked against [`SettingValue::setting_type`]; `None` when it
    /// still doesn't fit.
    fn from_setting(value: &Value) -> Option<Self>;
    fn to_setting(&self) -> Value;
}

impl SettingValue for f64 {
    fn setting_type() -> SettingType {
        SettingType::Number {
            min: None,
            max: None,
        }
    }
    fn from_setting(value: &Value) -> Option<f64> {
        value.as_f64().filter(|v| v.is_finite())
    }
    fn to_setting(&self) -> Value {
        Value::from(*self)
    }
}

impl SettingValue for f32 {
    fn setting_type() -> SettingType {
        SettingType::Number {
            min: Some(f32::MIN as f64),
            max: Some(f32::MAX as f64),
        }
    }
    fn from_setting(value: &Value) -> Option<f32> {
        value.as_f64().map(|v| v as f32).filter(|v| v.is_finite())
    }
    /// The shortest decimal that reads back as this `f32` (`0.3`, not `0.30000001192092896`),
    /// so a saved value passes its own range and step again.
    fn to_setting(&self) -> Value {
        Value::from(shortest_f64(*self))
    }
}

/// The `f64` nearest the shortest decimal that reads back as `v`.
fn shortest_f64(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(v as f64)
}

macro_rules! integer_setting {
    ($($t:ty),*) => {$(
        impl SettingValue for $t {
            fn setting_type() -> SettingType {
                SettingType::Integer { min: <$t>::MIN as f64, max: <$t>::MAX as f64 }
            }
            fn from_setting(value: &Value) -> Option<$t> {
                if let Some(v) = value.as_i64() {
                    return <$t>::try_from(v).ok();
                }
                if let Some(v) = value.as_u64() {
                    return <$t>::try_from(v).ok();
                }
                let v = value.as_f64()?;
                if v.fract() != 0.0 || v < <$t>::MIN as f64 || v > <$t>::MAX as f64 {
                    return None;
                }
                Some(v as $t)
            }
            fn to_setting(&self) -> Value {
                Value::from(*self)
            }
        }
    )*};
}

integer_setting!(i8, i16, i32, i64, u8, u16, u32, u64);

impl SettingValue for bool {
    fn setting_type() -> SettingType {
        SettingType::Boolean
    }
    fn from_setting(value: &Value) -> Option<bool> {
        value.as_bool()
    }
    fn to_setting(&self) -> Value {
        Value::from(*self)
    }
}

impl SettingValue for String {
    fn setting_type() -> SettingType {
        SettingType::String
    }
    fn from_setting(value: &Value) -> Option<String> {
        value.as_str().map(str::to_owned)
    }
    fn to_setting(&self) -> Value {
        Value::from(self.as_str())
    }
}

/// `x-visible-when`'s three forms.
#[derive(Clone, Debug, PartialEq)]
pub enum VisibleWhen {
    /// `field == value`
    Equals(&'static str, Value),
    /// `field != value`
    NotEquals(&'static str, Value),
    /// `field`, a boolean
    IsTrue(&'static str),
}

impl VisibleWhen {
    /// The setting it depends on.
    pub fn setting(&self) -> &'static str {
        match self {
            VisibleWhen::Equals(s, _) | VisibleWhen::NotEquals(s, _) | VisibleWhen::IsTrue(s) => s,
        }
    }

    /// The JSON Schema the values must match for the setting to show.
    pub fn schema(&self) -> Value {
        let condition = match self {
            VisibleWhen::Equals(_, v) => serde_json::json!({ "const": v }),
            VisibleWhen::NotEquals(_, v) => serde_json::json!({ "not": { "const": v } }),
            VisibleWhen::IsTrue(_) => serde_json::json!({ "const": true }),
        };
        let mut properties = Map::new();
        properties.insert(self.setting().to_owned(), condition);
        serde_json::json!({ "properties": properties })
    }

    /// Whether `values` (filled) show the setting.
    pub fn matches(&self, values: &Map<String, Value>) -> bool {
        let value = values.get(self.setting());
        match self {
            VisibleWhen::Equals(_, v) => value.is_some_and(|x| json_equal(x, v)),
            VisibleWhen::NotEquals(_, v) => !value.is_some_and(|x| json_equal(x, v)),
            VisibleWhen::IsTrue(_) => value == Some(&Value::Bool(true)),
        }
    }
}

fn json_equal(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// One setting, as `#[derive(Generator)]` describes a field.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingSpec {
    /// The field's name, the key in the values object.
    pub id: &'static str,
    pub title: &'static str,
    /// From the field's doc comment.
    pub description: Option<&'static str>,
    pub value_type: SettingType,
    pub group: Option<&'static str>,
    /// `mm`, `deg` or `percent`.
    pub unit: Option<&'static str>,
    /// `font`, `image`, `color` or `printer-axis`.
    pub kind: Option<&'static str>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    /// `multipleOf`.
    pub step: Option<f64>,
    /// Characters, for strings.
    pub min_length: Option<u32>,
    pub max_length: Option<u32>,
    pub default: Option<Value>,
    pub default_from: Option<ContextKey>,
    pub advanced: bool,
    /// Listed in the schema's `required`. A setting without a default is always required.
    pub required: bool,
    pub visible_when: Option<VisibleWhen>,
    /// Overrides the enum type's own titles.
    pub enum_titles: Option<Vec<&'static str>>,
}

impl SettingSpec {
    /// A setting with nothing but its id, title and type.
    pub fn new(id: &'static str, title: &'static str, value_type: SettingType) -> SettingSpec {
        SettingSpec {
            id,
            title,
            description: None,
            value_type,
            group: None,
            unit: None,
            kind: None,
            minimum: None,
            maximum: None,
            step: None,
            min_length: None,
            max_length: None,
            default: None,
            default_from: None,
            advanced: false,
            required: false,
            visible_when: None,
            enum_titles: None,
        }
    }

    /// The longest string it takes.
    pub fn effective_max_length(&self) -> u32 {
        self.max_length
            .map_or(MAX_STRING_LENGTH, |m| m.min(MAX_STRING_LENGTH))
    }

    /// The lowest and highest values it takes: its `range` within its field type's own limits.
    /// The schema writes these, so the form and the AI never offer a value the field can't hold.
    pub fn effective_range(&self) -> (Option<f64>, Option<f64>) {
        let (type_min, type_max) = self.value_type.limits();
        (
            max_option(self.minimum, type_min),
            min_option(self.maximum, type_max),
        )
    }

    /// Whether the schema lists it in `required`.
    pub fn is_required(&self) -> bool {
        self.required || self.default.is_none()
    }

    /// The enum's choices with their titles, `enum_titles` applied.
    pub fn options(&self) -> Vec<EnumOption> {
        let SettingType::Enum(options) = &self.value_type else {
            return Vec::new();
        };
        options
            .iter()
            .enumerate()
            .map(|(i, o)| EnumOption {
                value: o.value,
                title: self
                    .enum_titles
                    .as_ref()
                    .and_then(|t| t.get(i).copied())
                    .unwrap_or(o.title),
            })
            .collect()
    }

    /// Checks one value against this setting: its type, range, step and length.
    pub fn validate(&self, value: &Value) -> Vec<Finding> {
        let id = self.id;
        let wrong_type = || {
            vec![
                Finding::error("values.wrong_type")
                    .with("expected", self.value_type.name())
                    .about(id),
            ]
        };
        let mut findings = Vec::new();
        match &self.value_type {
            SettingType::Number { .. } | SettingType::Integer { .. } => {
                let Some(v) = value.as_f64() else {
                    return wrong_type();
                };
                if matches!(self.value_type, SettingType::Integer { .. }) && v.fract() != 0.0 {
                    return wrong_type();
                }
                let (minimum, maximum) = self.effective_range();
                if let Some(m) = minimum.filter(|&m| v < m) {
                    findings.push(
                        Finding::error("values.below_minimum")
                            .with("minimum", m)
                            .with("value", value.clone())
                            .about(id),
                    );
                }
                if let Some(m) = maximum.filter(|&m| v > m) {
                    findings.push(
                        Finding::error("values.above_maximum")
                            .with("maximum", m)
                            .with("value", value.clone())
                            .about(id),
                    );
                }
                if let Some(step) = self.step.filter(|&s| s > 0.0) {
                    let ratio = v / step;
                    if (ratio - ratio.round()).abs() > 1e-9 * ratio.abs().max(1.0) {
                        findings.push(
                            Finding::error("values.off_step")
                                .with("step", step)
                                .with("value", value.clone())
                                .about(id),
                        );
                    }
                }
            }
            SettingType::Boolean => {
                if !value.is_boolean() {
                    return wrong_type();
                }
            }
            SettingType::String => {
                let Some(s) = value.as_str() else {
                    return wrong_type();
                };
                let length = s.chars().count();
                if let Some(m) = self.min_length.filter(|&m| length < m as usize) {
                    findings.push(
                        Finding::error("values.too_short")
                            .with("minimum", m)
                            .about(id),
                    );
                }
                let max = self.effective_max_length();
                if length > max as usize {
                    findings.push(
                        Finding::error("values.too_long")
                            .with("maximum", max)
                            .about(id),
                    );
                }
            }
            SettingType::Enum(options) => {
                if !value
                    .as_str()
                    .is_some_and(|s| options.iter().any(|o| o.value == s))
                {
                    let values: Vec<&str> = options.iter().map(|o| o.value).collect();
                    findings.push(
                        Finding::error("values.not_an_option")
                            .with("options", values)
                            .with("value", value.clone())
                            .about(id),
                    );
                }
            }
        }
        findings
    }
}

fn max_option(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

fn min_option(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Fills and checks a values object: unknown keys, wrong types and values out of range become
/// error findings (all of them, not just the first). A missing value takes its context value
/// when the setting has `x-default-from` and the context has a value that passes the setting's
/// own checks, and its `default` otherwise.
pub fn resolve(
    specs: &[SettingSpec],
    values: &Value,
    cx: &Context,
) -> Result<Map<String, Value>, Vec<Finding>> {
    let empty = Map::new();
    let given = match values {
        Value::Object(map) => map,
        Value::Null => &empty,
        _ => return Err(vec![Finding::error("values.not_object")]),
    };
    let mut findings = Vec::new();
    let mut unknown: Vec<&String> = given
        .keys()
        .filter(|k| !specs.iter().any(|s| s.id == k.as_str()))
        .collect();
    unknown.sort();
    for key in unknown {
        findings.push(
            Finding::error("values.unknown_setting")
                .with("setting", key.as_str())
                .about(key),
        );
    }
    let mut resolved = Map::new();
    for spec in specs {
        let value = match given.get(spec.id) {
            Some(v) => {
                let problems = spec.validate(v);
                if !problems.is_empty() {
                    findings.extend(problems);
                    continue;
                }
                v.clone()
            }
            None => {
                let from_context = spec
                    .default_from
                    .and_then(|key| cx.value(key))
                    .filter(|v| spec.validate(v).is_empty());
                match from_context.or_else(|| spec.default.clone()) {
                    Some(v) => v,
                    None => {
                        findings.push(Finding::error("values.missing").about(spec.id));
                        continue;
                    }
                }
            }
        };
        resolved.insert(spec.id.to_owned(), value);
    }
    if findings.is_empty() {
        Ok(resolved)
    } else {
        Err(findings)
    }
}

/// A resolved value as its field's type; a finding when it doesn't fit.
pub fn take<T: SettingValue>(resolved: &Map<String, Value>, id: &str) -> Result<T, Finding> {
    resolved.get(id).and_then(T::from_setting).ok_or_else(|| {
        Finding::error("values.wrong_type")
            .with("expected", T::setting_type().name())
            .about(id)
    })
}

/// A default written in an attribute, put in its field type's JSON form (`14` for an `f64` field
/// becomes `14.0`); left as written when it doesn't fit, for [`crate::lint`] to report.
pub fn default_value<T: SettingValue>(value: Value) -> Value {
    T::from_setting(&value)
        .map(|v| v.to_setting())
        .unwrap_or(value)
}
