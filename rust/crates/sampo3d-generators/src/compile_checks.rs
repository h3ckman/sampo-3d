// SPDX-License-Identifier: MPL-2.0
//! What `#[derive(Generator)]` refuses at compile time. Each block differs from a sound
//! generator in one attribute.
//!
//! The sound one:
//! ```
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             group(id = "a", title = "A"), output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(group = "a", default = true)]
//!     on: bool,
//!     #[setting(group = "a", length = 1..=200, default = "x", visible_when = "on")]
//!     text: String,
//! }
//! ```
//!
//! `visible_when` with an expression beyond its three forms:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = true)]
//!     on: bool,
//!     #[setting(default = 1.0, visible_when = "on && on")]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = true)]
//!     on: bool,
//!     #[setting(default = 1.0, visible_when = "!on")]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = 2.0)]
//!     width: f64,
//!     #[setting(default = 1.0, visible_when = "width > 3")]
//!     size: f64,
//! }
//! ```
//! naming no setting:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = 1.0, visible_when = "missing == 3")]
//!     size: f64,
//! }
//! ```
//! comparing a boolean with a word, or `field` alone on a number:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = true)]
//!     on: bool,
//!     #[setting(default = 1.0, visible_when = "on == yes")]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = 2.0)]
//!     width: f64,
//!     #[setting(default = 1.0, visible_when = "width")]
//!     size: f64,
//! }
//! ```
//! An unknown unit, kind, context key or group; a string longer than 200; an unknown attribute:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(unit = "inch", default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(kind = "texture", default = "x")]
//!     image: String,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default_from = "printer.speed", default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(group = "a", default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(length = 1..=201, default = "x")]
//!     text: String,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(colour = "red", default = 1.0)]
//!     size: f64,
//! }
//! ```
//! A half-open range, and a generator without an output:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(range = 1.0..10.0, default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test")]
//! struct G {
//!     #[setting(default = 1.0)]
//!     size: f64,
//! }
//! ```
//! An attribute on a field of the wrong type:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(range = 1..=3, default = "x")]
//!     text: String,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(step = 0.5, default = true)]
//!     on: bool,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(unit = "mm", default = "x")]
//!     text: String,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(length = 1..=3, default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(kind = "font", default = 1.0)]
//!     size: f64,
//! }
//! ```
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(enum_titles = ["A"], default = "x")]
//!     text: String,
//! }
//! ```
//! `default_from` without a `default`:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! /// A test generator.
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(range = 0.0..=1.0, default_from = "printer.fit_clearance")]
//!     clearance: f64,
//! }
//! ```
//! No summary: neither a doc comment nor `summary`:
//! ```compile_fail
//! # use sampo3d_generators::*;
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(default = 1.0)]
//!     size: f64,
//! }
//! ```
//! but `summary` alone is enough:
//! ```
//! # use sampo3d_generators::*;
//! #[derive(Generator)]
//! #[generator(id = "g", version = 1, core = "1.0", title = "G", category = "test",
//!             summary = "A test generator.", output(id = "g", title = "G"))]
//! struct G {
//!     #[setting(range = 0.0..=1.0, default = 0.2, default_from = "printer.fit_clearance")]
//!     clearance: f32,
//!     #[setting(kind = "font", default = "x")]
//!     font: String,
//! }
//! ```
