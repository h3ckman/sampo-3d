// SPDX-License-Identifier: MPL-2.0
//! The generators through UniFFI (VK-14). Manifests, values, context and findings cross as JSON
//! strings, so adding a generator never changes this interface; meshes cross as flat arrays
//! (three `f32` per position, three `u32` per triangle).
//!
//! No panic crosses the boundary: each call catches one and returns it as an error (a build),
//! an error finding (a check) or no manifests.
//!
//! The shipped generators are sampo3d-catalog's; [`fonts`] and [`register_font`] reach its
//! font table, which the text generators' `font` setting names ids in.
//!
//! [`mesh_tools`] carries the mesh tools (repair, plane cut, decimate, scale, `MeshRecipe`
//! replay) to the same Swift product.
//!
//! Besides the shipped generators there is one hidden one, [`selftest::ID`] (`core-selftest`),
//! which [`manifests`] never lists but [`check`] and [`build`] find by id: each platform builds
//! it to check its build of the core end to end.
#![forbid(unsafe_code)]

use std::any::Any;
use std::panic::{AssertUnwindSafe, UnwindSafe, catch_unwind};
use std::sync::{Arc, OnceLock};

use sampo3d_generators::{BuildError, Built, CancelFlag, Context, Finding, Preview, Registry};
use sampo3d_mesh::{Bounds, Stats};
use serde_json::Value;

pub mod mesh_tools;
pub mod selftest;

uniffi::setup_scaffolding!();

/// The shipped generators, the ones [`manifests`] lists.
fn shipped() -> &'static Registry {
    static SHIPPED: OnceLock<Registry> = OnceLock::new();
    SHIPPED.get_or_init(sampo3d_catalog::registry)
}

/// The generators found by id only.
fn hidden() -> &'static Registry {
    static HIDDEN: OnceLock<Registry> = OnceLock::new();
    HIDDEN.get_or_init(|| {
        let mut registry = Registry::new();
        // Registering into an empty registry can't collide.
        let _ = registry.register::<selftest::SelfTest>();
        registry
    })
}

/// The registry that holds `id`: the shipped one unless only the hidden one does.
fn registry_for(id: &str) -> &'static Registry {
    if !shipped().ids().contains(&id) && hidden().ids().contains(&id) {
        hidden()
    } else {
        shipped()
    }
}

/// A flag Swift (or Kotlin) sets to stop a running build; the build stops at its next
/// checkpoint and returns [`GeneratorsError::Cancelled`].
#[derive(uniffi::Object, Debug, Default)]
pub struct CancelHandle {
    flag: CancelFlag,
}

#[uniffi::export]
impl CancelHandle {
    /// A handle that isn't cancelled.
    #[uniffi::constructor]
    pub fn new() -> Arc<CancelHandle> {
        Arc::new(CancelHandle::default())
    }

    /// Stops every build given this handle, now or later.
    pub fn cancel(&self) {
        self.flag.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.is_cancelled()
    }
}

/// An axis-aligned box in millimeters: x, y and z each.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PartBounds {
    pub min: Vec<f32>,
    pub max: Vec<f32>,
}

/// A part's measures.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PartStats {
    /// Cubic millimeters.
    pub volume: f64,
    /// Square millimeters.
    pub area: f64,
    /// `None` for a part without positions.
    pub bounds: Option<PartBounds>,
    /// Connected pieces.
    pub pieces: u64,
    pub triangles: u64,
    /// Every edge is shared by exactly two triangles.
    pub watertight: bool,
}

/// One part a build made.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct BuiltPart {
    /// One of the manifest's `outputs`.
    pub id: String,
    /// x, y, z per position, millimeters, Z up.
    pub positions: Vec<f32>,
    /// Three per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    pub stats: PartStats,
}

/// A finished build.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct BuiltParts {
    pub parts: Vec<BuiltPart>,
    /// The check's warnings, a JSON array of findings.
    pub findings_json: String,
    /// The values filled from the context and defaults, a JSON object: what a saved run records.
    pub values_json: String,
}

/// One output as a preview draws it: its pieces (a plate, each letter) as separate closed shells
/// in one mesh, not one solid. For the screen only: never saved, printed or exported.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PreviewPart {
    /// One of the manifest's `outputs`, the one this previews.
    pub id: String,
    /// x, y, z per position, millimeters, Z up.
    pub positions: Vec<f32>,
    /// Three per triangle, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    /// `None` for a part without positions.
    pub bounds: Option<PartBounds>,
}

/// What a preview draws.
#[derive(uniffi::Enum, Clone, Debug, PartialEq)]
pub enum PreviewContent {
    /// Each output's pieces as separate shells, without the booleans that join them.
    Separate { parts: Vec<PreviewPart> },
    /// The exact build: this generator has no faster preview, so this is what Save builds.
    Exact { built: BuiltParts },
}

/// A finished preview.
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct PreviewedParts {
    pub content: PreviewContent,
    /// The check's warnings, with `parts.larger_than_bed` as a build adds it: a JSON array of
    /// findings.
    pub findings_json: String,
    /// The values filled from the context and defaults, a JSON object.
    pub values_json: String,
    /// The box around the preview's own meshes, which `parts.larger_than_bed` is judged by. For a
    /// separate preview it matches the exact build's box because the generator guarantees that;
    /// the tests allow 0.001 mm.
    pub bounds: Option<PartBounds>,
}

/// Why a build made nothing.
#[derive(uniffi::Error, Clone, Debug, PartialEq)]
pub enum GeneratorsError {
    /// The values or the generator's check found errors: a JSON array of findings.
    Invalid { findings_json: String },
    /// The build's [`CancelHandle`] was cancelled.
    Cancelled,
    /// No generator has this id.
    UnknownGenerator { id: String },
    /// The geometry failed: one finding, as JSON.
    Failed { finding_json: String },
    /// `what` (`values` or `context`) isn't the JSON it should be.
    BadJson { what: String, reason: String },
    /// The core panicked; a bug in the core, never in the values.
    Panicked { reason: String },
}

impl std::fmt::Display for GeneratorsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GeneratorsError::Invalid { findings_json } => write!(f, "invalid: {findings_json}"),
            GeneratorsError::Cancelled => write!(f, "cancelled"),
            GeneratorsError::UnknownGenerator { id } => write!(f, "no generator {id}"),
            GeneratorsError::Failed { finding_json } => write!(f, "failed: {finding_json}"),
            GeneratorsError::BadJson { what, reason } => write!(f, "bad {what} JSON: {reason}"),
            GeneratorsError::Panicked { reason } => write!(f, "the core panicked: {reason}"),
        }
    }
}

impl std::error::Error for GeneratorsError {}

fn panic_reason(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown".to_owned()
    }
}

fn to_json<T: serde::Serialize + ?Sized>(value: &T) -> String {
    // Findings and values are maps of strings, numbers and arrays: they always serialize.
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// Parses the values (an empty string is `{}`) and the context (an empty string or `null` is
/// the empty context).
fn inputs(values_json: &str, context_json: &str) -> Result<(Value, Context), GeneratorsError> {
    let values = if values_json.trim().is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_str(values_json).map_err(|e| GeneratorsError::BadJson {
            what: "values".to_owned(),
            reason: e.to_string(),
        })?
    };
    let context = if context_json.trim().is_empty() {
        Context::default()
    } else {
        serde_json::from_str::<Value>(context_json)
            .and_then(|v| Context::from_json(&v))
            .map_err(|e| GeneratorsError::BadJson {
                what: "context".to_owned(),
                reason: e.to_string(),
            })?
    };
    Ok((values, context))
}

/// The core's version, which manifests' `core` is compared with.
#[uniffi::export]
pub fn core_version() -> String {
    sampo3d_generators::CORE_VERSION.to_owned()
}

/// Every shipped generator's manifest (forge `spec/generator.schema.json`, format 2), as a JSON
/// array in the registry's order. Hidden generators aren't listed. A panic while listing is a
/// bug, reported as `Panicked`, never an empty list.
#[uniffi::export]
pub fn manifests() -> Result<String, GeneratorsError> {
    listing(|| to_json(&shipped().all()))
}

/// Every font the text generators can use, as a JSON array in picker order (bundled fonts first,
/// then registered ones): each `{id, name, group, joins_letters, needs_big_sizes, bundled,
/// license, sha256}`, `group` and `license` `null` for a registered font. A panic while listing
/// is a bug, reported as `Panicked`, never an empty list.
#[uniffi::export]
pub fn fonts() -> Result<String, GeneratorsError> {
    listing(|| to_json(&sampo3d_catalog::fonts()))
}

/// A list as JSON, from `list`; a panic while listing is [`GeneratorsError::Panicked`].
fn listing(list: impl FnOnce() -> String + UnwindSafe) -> Result<String, GeneratorsError> {
    catch_unwind(list).map_err(|payload| GeneratorsError::Panicked {
        reason: panic_reason(payload),
    })
}

/// Adds a font file (TrueType or OpenType), such as one of the device's own, under `id`, so a
/// text generator's `font` setting can name it; returns its entry as in [`fonts`], as JSON.
/// The id starts with `device-` and has at most 200 characters, so a bundled font added later
/// never takes an id a saved model names. A refused font comes back as
/// [`GeneratorsError::Invalid`] with one finding: `text.bad_font_id` (`font`, `reason`:
/// `not_device`, `too_long` or `taken`) or `text.invalid_font` (`reason`).
#[uniffi::export]
pub fn register_font(id: String, bytes: Vec<u8>) -> Result<String, GeneratorsError> {
    catch_unwind(AssertUnwindSafe(|| {
        sampo3d_catalog::register_font(&id, bytes)
            .map(|info| to_json(&info))
            .map_err(|finding| GeneratorsError::Invalid {
                findings_json: to_json(&[finding]),
            })
    }))
    .unwrap_or_else(|payload| {
        Err(GeneratorsError::Panicked {
            reason: panic_reason(payload),
        })
    })
}

/// The findings for these values, as a JSON array: the values' own errors, or else the
/// generator's check. Besides the registry's keys: `values.not_json` and `context.not_json`
/// (`reason`) when an input isn't JSON, and `generator.panicked` (`reason`) for a bug in the
/// core.
#[uniffi::export]
pub fn check(id: String, values_json: String, context_json: String) -> String {
    let findings = catch_unwind(|| match inputs(&values_json, &context_json) {
        Ok((values, context)) => registry_for(&id).check(&id, &values, &context),
        Err(GeneratorsError::BadJson { what, reason }) => {
            vec![Finding::error(format!("{what}.not_json")).with("reason", reason)]
        }
        Err(other) => vec![Finding::error("generator.panicked").with("reason", other.to_string())],
    })
    .unwrap_or_else(|payload| {
        vec![Finding::error("generator.panicked").with("reason", panic_reason(payload))]
    });
    to_json(&findings)
}

/// Checks the values and builds the parts, stopping early once `cancel` is cancelled.
#[uniffi::export]
pub fn build(
    id: String,
    values_json: String,
    context_json: String,
    cancel: Arc<CancelHandle>,
) -> Result<BuiltParts, GeneratorsError> {
    catch_unwind(AssertUnwindSafe(|| {
        build_inner(&id, &values_json, &context_json, &cancel)
    }))
    .unwrap_or_else(|payload| {
        Err(GeneratorsError::Panicked {
            reason: panic_reason(payload),
        })
    })
}

/// Checks the values once and returns what to draw while they're being edited: a generator's
/// separate parts, or its exact build when it has no faster preview, said in
/// [`PreviewContent`]. Stops early once `cancel` is cancelled. For the screen only: Save, Print
/// and export call [`build`].
#[uniffi::export]
pub fn preview(
    id: String,
    values_json: String,
    context_json: String,
    cancel: Arc<CancelHandle>,
) -> Result<PreviewedParts, GeneratorsError> {
    catch_unwind(AssertUnwindSafe(|| {
        let (values, context) = call_inputs(&values_json, &context_json, &cancel)?;
        let previewed = registry_for(&id)
            .preview(&id, &values, &context)
            .map_err(error)?;
        let content = match &previewed.preview {
            Preview::Separate(parts) => PreviewContent::Separate {
                parts: parts
                    .iter()
                    .map(|part| PreviewPart {
                        id: part.id.clone(),
                        positions: part.mesh.positions.iter().flatten().copied().collect(),
                        indices: part.mesh.flat_indices(),
                        bounds: part.mesh.bounds().map(part_bounds),
                    })
                    .collect(),
            },
            Preview::Exact(parts) => PreviewContent::Exact {
                built: built_parts(&Built {
                    parts: parts.clone(),
                    findings: previewed.findings.clone(),
                    values: previewed.values.clone(),
                }),
            },
        };
        Ok(PreviewedParts {
            content,
            findings_json: to_json(&previewed.findings),
            values_json: to_json(&previewed.values),
            bounds: previewed.bounds.map(part_bounds),
        })
    }))
    .unwrap_or_else(|payload| {
        Err(GeneratorsError::Panicked {
            reason: panic_reason(payload),
        })
    })
}

/// A call's values and context, the context carrying `cancel`'s flag; `Cancelled` already when
/// it is.
fn call_inputs(
    values_json: &str,
    context_json: &str,
    cancel: &CancelHandle,
) -> Result<(Value, Context), GeneratorsError> {
    if cancel.is_cancelled() {
        return Err(GeneratorsError::Cancelled);
    }
    let (values, context) = inputs(values_json, context_json)?;
    Ok((values, context.with_cancel(cancel.flag.clone())))
}

fn error(e: BuildError) -> GeneratorsError {
    match e {
        BuildError::Invalid { findings } => GeneratorsError::Invalid {
            findings_json: to_json(&findings),
        },
        BuildError::Cancelled => GeneratorsError::Cancelled,
        BuildError::UnknownGenerator { id } => GeneratorsError::UnknownGenerator { id },
        BuildError::Failed { finding } => GeneratorsError::Failed {
            finding_json: to_json(&finding),
        },
    }
}

fn build_inner(
    id: &str,
    values_json: &str,
    context_json: &str,
    cancel: &CancelHandle,
) -> Result<BuiltParts, GeneratorsError> {
    let (values, context) = call_inputs(values_json, context_json, cancel)?;
    let built = registry_for(id)
        .build(id, &values, &context)
        .map_err(error)?;
    Ok(built_parts(&built))
}

fn built_parts(built: &Built) -> BuiltParts {
    BuiltParts {
        parts: built
            .parts
            .iter()
            .map(|part| BuiltPart {
                id: part.id.clone(),
                positions: part.mesh.positions.iter().flatten().copied().collect(),
                indices: part.mesh.flat_indices(),
                stats: stats(part.stats()),
            })
            .collect(),
        findings_json: to_json(&built.findings),
        values_json: to_json(&built.values),
    }
}

fn part_bounds(b: Bounds) -> PartBounds {
    PartBounds {
        min: b.min.to_vec(),
        max: b.max.to_vec(),
    }
}

fn stats(stats: Stats) -> PartStats {
    PartStats {
        volume: stats.volume,
        area: stats.area,
        bounds: stats.bounds.map(part_bounds),
        pieces: stats.pieces as u64,
        triangles: stats.triangles as u64,
        watertight: stats.watertight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn findings(json: &str) -> Vec<Finding> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_self_test_is_hidden_but_buildable() {
        let listed: Vec<Value> = serde_json::from_str(&manifests().unwrap()).unwrap();
        assert!(listed.iter().all(|m| m["id"] != selftest::ID));
        assert_eq!(check(selftest::ID.into(), "{}".into(), "".into()), "[]");
        assert!(hidden().lint().is_empty(), "{:?}", hidden().lint());
        assert_eq!(hidden().manifest(selftest::ID).unwrap()["category"], "test");
    }

    #[test]
    fn the_self_test_is_a_cube_with_a_hole() {
        let built = build(
            selftest::ID.into(),
            "{}".into(),
            "null".into(),
            CancelHandle::new(),
        )
        .unwrap();
        assert_eq!(built.parts.len(), 1);
        let part = &built.parts[0];
        assert_eq!(part.id, "body");
        assert!(part.stats.watertight);
        assert_eq!(part.stats.pieces, 1);
        let expected = 6430.324898;
        assert!((part.stats.volume - expected).abs() / expected < 1e-3);
        let bounds = part.stats.bounds.clone().unwrap();
        for k in 0..3 {
            assert!(bounds.min[k].abs() < 1e-3 && (bounds.max[k] - 20.0).abs() < 1e-3);
        }
        assert_eq!(part.positions.len() % 3, 0);
        assert_eq!(part.indices.len() as u64, part.stats.triangles * 3);
        let values: Value = serde_json::from_str(&built.values_json).unwrap();
        assert_eq!(values, serde_json::json!({"size": 20.0, "repeats": 1}));
        assert_eq!(built.findings_json, "[]");
    }

    #[test]
    fn a_cancelled_handle_stops_the_build() {
        let cancel = CancelHandle::new();
        cancel.cancel();
        let result = build(selftest::ID.into(), "{}".into(), "".into(), cancel);
        assert_eq!(result, Err(GeneratorsError::Cancelled));
    }

    #[test]
    fn cancelling_stops_a_running_build() {
        let cancel = CancelHandle::new();
        let handle = cancel.clone();
        let started = std::time::Instant::now();
        let build = std::thread::spawn(move || {
            build(
                selftest::ID.into(),
                r#"{"repeats": 10000}"#.into(),
                "".into(),
                handle,
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        cancel.cancel();
        assert_eq!(build.join().unwrap(), Err(GeneratorsError::Cancelled));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn unknown_ids_and_bad_json_are_reported() {
        let unknown = findings(&check("nope".into(), "{}".into(), "".into()));
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].key, "generator.unknown");
        assert_eq!(unknown[0].arguments["id"], "nope");
        assert_eq!(
            build("nope".into(), "{}".into(), "".into(), CancelHandle::new()),
            Err(GeneratorsError::UnknownGenerator { id: "nope".into() })
        );
        let bad = findings(&check(selftest::ID.into(), "{".into(), "".into()));
        assert_eq!(bad[0].key, "values.not_json");
        let bad = findings(&check(selftest::ID.into(), "{}".into(), "[1]".into()));
        assert_eq!(bad[0].key, "context.not_json");
        assert!(matches!(
            build(selftest::ID.into(), "{}".into(), "{".into(), CancelHandle::new()),
            Err(GeneratorsError::BadJson { what, .. }) if what == "context"
        ));
    }

    #[test]
    fn bad_values_come_back_as_findings() {
        let out = findings(&check(
            selftest::ID.into(),
            r#"{"size": 2}"#.into(),
            "".into(),
        ));
        assert_eq!(out[0].key, "values.below_minimum");
        let Err(GeneratorsError::Invalid { findings_json }) = build(
            selftest::ID.into(),
            r#"{"size": "big"}"#.into(),
            "".into(),
            CancelHandle::new(),
        ) else {
            panic!("expected invalid values");
        };
        assert_eq!(findings(&findings_json)[0].key, "values.wrong_type");
    }

    #[test]
    fn the_bed_warning_travels_with_the_parts() {
        let context = r#"{"printer": {"bed": {"width": 10, "depth": 10, "height": 10}}}"#;
        let built = build(
            selftest::ID.into(),
            "{}".into(),
            context.into(),
            CancelHandle::new(),
        )
        .unwrap();
        assert_eq!(
            findings(&built.findings_json)[0].key,
            "parts.larger_than_bed"
        );
    }

    #[test]
    fn the_catalog_is_listed() {
        let listed: Vec<Value> = serde_json::from_str(&manifests().unwrap()).unwrap();
        let ids: Vec<&str> = listed.iter().map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            [
                "text-keychain",
                "name-plate",
                "spacer",
                "round-holder",
                "box-with-lid",
                "block",
                "basic-shape"
            ]
        );
        let built = build(
            "text-keychain".into(),
            r#"{"text": "Mia"}"#.into(),
            "".into(),
            CancelHandle::new(),
        )
        .unwrap();
        assert!(built.parts[0].stats.watertight);
        assert_eq!(built.parts[0].stats.pieces, 1);
    }

    #[test]
    fn fonts_are_listed_and_registered() {
        let listed: Vec<Value> = serde_json::from_str(&fonts().unwrap()).unwrap();
        let fredoka = listed.iter().find(|f| f["id"] == "fredoka-bold").unwrap();
        for key in [
            "id",
            "name",
            "group",
            "joins_letters",
            "needs_big_sizes",
            "bundled",
            "sha256",
        ] {
            assert!(fredoka.get(key).is_some(), "{key}");
        }
        assert_eq!(fredoka["bundled"], true);
        assert_eq!(fredoka["group"], "rounded");

        let Err(GeneratorsError::Invalid { findings_json }) =
            register_font("device-ffi-junk".into(), vec![1, 2, 3])
        else {
            panic!("junk bytes registered");
        };
        assert_eq!(findings(&findings_json)[0].key, "text.invalid_font");

        let bytes = include_bytes!("../../../../third_party/fonts/pacifico/Pacifico-Regular.ttf");
        let info: Value = serde_json::from_str(
            &register_font("device-ffi-pacifico".into(), bytes.to_vec()).unwrap(),
        )
        .unwrap();
        assert_eq!(info["id"], "device-ffi-pacifico");
        assert_eq!(info["bundled"], false);
        let Err(GeneratorsError::Invalid { findings_json }) =
            register_font("device-ffi-pacifico".into(), bytes.to_vec())
        else {
            panic!("an id registered twice");
        };
        let refused = &findings(&findings_json)[0];
        assert_eq!(refused.key, "text.bad_font_id");
        assert_eq!(refused.arguments["reason"], "taken");
        let Err(GeneratorsError::Invalid { findings_json }) =
            register_font("pacifico-2".into(), bytes.to_vec())
        else {
            panic!("an id without device- registered");
        };
        assert_eq!(
            findings(&findings_json)[0].arguments["reason"],
            "not_device"
        );
        let out = check(
            "name-plate".into(),
            r#"{"text": "Emma", "font": "device-ffi-pacifico"}"#.into(),
            "".into(),
        );
        assert_eq!(out, "[]");
    }

    #[test]
    fn panics_become_reasons() {
        let payload = catch_unwind(|| panic!("boom")).unwrap_err();
        assert_eq!(panic_reason(payload), "boom");
    }

    #[test]
    fn a_panic_while_listing_is_reported_not_an_empty_list() {
        let listed = listing(|| panic!("listing broke"));
        assert_eq!(
            listed,
            Err(GeneratorsError::Panicked {
                reason: "listing broke".to_owned()
            })
        );
    }

    #[test]
    fn a_generator_without_a_preview_previews_its_exact_build() {
        let previewed = preview(
            selftest::ID.into(),
            "{}".into(),
            "".into(),
            CancelHandle::new(),
        )
        .unwrap();
        let built = build(
            selftest::ID.into(),
            "{}".into(),
            "".into(),
            CancelHandle::new(),
        )
        .unwrap();
        assert_eq!(previewed.findings_json, built.findings_json);
        assert_eq!(previewed.bounds, built.parts[0].stats.bounds);
        assert_eq!(previewed.content, PreviewContent::Exact { built });
    }

    #[test]
    fn a_keychain_previews_its_parts_separately_with_the_builds_measures() {
        let values = r#"{"text": "Mia"}"#;
        let context = r#"{"printer": {"bed": {"width": 20, "depth": 20, "height": 20}}}"#;
        let previewed = preview(
            "text-keychain".into(),
            values.into(),
            context.into(),
            CancelHandle::new(),
        )
        .unwrap();
        let built = build(
            "text-keychain".into(),
            values.into(),
            context.into(),
            CancelHandle::new(),
        )
        .unwrap();
        let PreviewContent::Separate { parts } = &previewed.content else {
            panic!("not separate: {:?}", previewed.content);
        };
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].id, "keychain");
        assert_eq!(parts[0].positions.len() % 3, 0);
        assert_eq!(parts[0].indices.len() % 3, 0);
        assert_eq!(parts[0].bounds, previewed.bounds);
        let exact = built.parts[0].stats.bounds.clone().unwrap();
        let drawn = previewed.bounds.clone().unwrap();
        for k in 0..3 {
            assert!((exact.min[k] - drawn.min[k]).abs() < 1e-3);
            assert!((exact.max[k] - drawn.max[k]).abs() < 1e-3);
        }
        assert_eq!(
            findings(&previewed.findings_json),
            findings(&built.findings_json)
        );
        assert!(previewed.findings_json.contains("parts.larger_than_bed"));
        assert_eq!(previewed.values_json, built.values_json);
    }

    #[test]
    fn a_preview_fails_and_stops_as_a_build_does() {
        let cancel = CancelHandle::new();
        cancel.cancel();
        assert_eq!(
            preview(selftest::ID.into(), "{}".into(), "".into(), cancel),
            Err(GeneratorsError::Cancelled)
        );
        assert!(matches!(
            preview(
                "text-keychain".into(),
                r#"{"text": 7}"#.into(),
                "".into(),
                CancelHandle::new()
            ),
            Err(GeneratorsError::Invalid { .. })
        ));
        assert!(matches!(
            preview("nope".into(), "{}".into(), "".into(), CancelHandle::new()),
            Err(GeneratorsError::UnknownGenerator { .. })
        ));
        assert!(matches!(
            preview(
                "text-keychain".into(),
                "{".into(),
                "".into(),
                CancelHandle::new()
            ),
            Err(GeneratorsError::BadJson { .. })
        ));
    }
}
