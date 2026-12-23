// SPDX-License-Identifier: MPL-2.0
//! Generators: parametric parts as code, their settings as data.
//!
//! A generator is a struct of settings with `#[derive(Generator)]`, which describes it as a
//! manifest (forge `spec/generator.schema.json`, format 2: metadata plus a JSON Schema 2020-12
//! settings object) and reads a JSON values object into the struct, turning every bad value into
//! an error [`Finding`]. Its [`Build`] impl adds cross-setting checks and makes the named parts.
//! A [`Registry`] holds the generators and is what other languages call: values and context
//! cross as JSON, so adding a generator never changes the FFI.
//!
//! This crate is the contract only: the generators the core ships, their committed manifests and
//! the check that the two match live in `sampo3d-catalog`, whose `registry()` holds them.
//!
//! ```
//! use sampo3d_generators::{Build, BuildError, Context, Generator, Parts, Registry};
//! use sampo3d_mesh::Mesh;
//!
//! /// A cube.
//! #[derive(Generator)]
//! #[generator(id = "cube", version = 1, core = "1.0", title = "Cube", category = "basic",
//!             keywords = ["cube"], group(id = "size", title = "Size"),
//!             output(id = "cube", title = "Cube"))]
//! struct Cube {
//!     /// The length of each edge.
//!     #[setting(group = "size", unit = "mm", range = 1.0..=100.0, default = 20.0)]
//!     size: f64,
//! }
//!
//! impl Build for Cube {
//!     fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
//!         cx.checkpoint()?;
//!         let s = self.size as f32;
//!         Ok(Parts::one("cube", Mesh::axis_box([0.0; 3], [s; 3])))
//!     }
//! }
//!
//! let mut registry = Registry::new();
//! registry.register::<Cube>().unwrap();
//! let built = registry.build("cube", &serde_json::json!({}), &Context::default()).unwrap();
//! assert!((built.parts.stats().volume - 8000.0).abs() < 1e-6);
//! ```
#![forbid(unsafe_code)]

extern crate self as sampo3d_generators;

#[cfg(doctest)]
mod compile_checks;
pub mod context;
pub mod finding;
pub mod manifest;
pub mod parts;
pub mod registry;
pub mod settings;

pub use context::{Bed, CancelFlag, Context, ContextKey, Preferences, Printer};
pub use finding::{Finding, Severity};
pub use manifest::{GeneratorInfo, Group, Output, Preset, lint, to_canonical_json};
pub use parts::{BuildError, Built, Part, Parts, Preview, PreviewPart, Previewed};
pub use registry::{DuplicateGenerator, Registry};
pub use sampo3d_generators_derive::{Generator, SettingEnum};
pub use sampo3d_mesh::{Bounds, Mesh, Stats};
pub use settings::{EnumOption, SettingSpec, SettingType, SettingValue, VisibleWhen};

/// Used by the derive's generated code.
#[doc(hidden)]
pub use serde_json;

/// The core's version, which manifests' `core` is compared with.
pub const CORE_VERSION: &str = "1.0";

/// A generator's description and values, written by `#[derive(Generator)]`.
pub trait Generator: Sized {
    fn info() -> GeneratorInfo;
    fn settings() -> Vec<SettingSpec>;
    /// Reads a values object, filling missing values from the context and the defaults; every
    /// unknown, mistyped or out-of-range value becomes an error finding.
    fn from_values(values: &serde_json::Value, cx: &Context) -> Result<Self, Vec<Finding>>;
    /// The values object for these settings, every value present.
    fn to_values(&self) -> serde_json::Value;

    fn manifest() -> serde_json::Value {
        manifest::manifest(&Self::info(), &Self::settings())
    }
}

/// What a generator does with its values: each is a pure function of the values and context.
///
/// The [`Registry`] runs `check` once per call, then `build` (Save, Print and export: the only
/// path to a file) or `preview` (while the values are being edited).
pub trait Build {
    /// Cross-setting rules, each finding naming the settings it's about. An error stops the
    /// build; a warning is shown beside the preview.
    fn check(&self, _cx: &Context) -> Vec<Finding> {
        Vec::new()
    }

    /// The parts, named by the manifest's outputs. Long builds call `cx.checkpoint()?` between
    /// steps so a stale build stops early.
    fn build(&self, cx: &Context) -> Result<Parts, BuildError>;

    /// What to draw while the values are being edited, after the same check as a build.
    ///
    /// The default is the exact build, said in the type: [`Preview::Exact`]. A generator whose
    /// build joins pieces with booleans can return them unjoined instead,
    /// [`Preview::Separate`]. Its box must match the exact build's (the tests allow 0.001 mm):
    /// the size shown and the bed-fit warning come from the preview's own box, so they don't
    /// change on Save. It skips only booleans, never a check, calls
    /// `cx.checkpoint()?` between steps as `build` does, and gives the same preview for the same
    /// values.
    fn preview(&self, cx: &Context) -> Result<Preview, BuildError> {
        self.build(cx).map(Preview::Exact)
    }
}
