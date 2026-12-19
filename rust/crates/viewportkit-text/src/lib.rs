// SPDX-License-Identifier: MPL-2.0
//! Text for the generators: fonts, shaping, and glyph outlines as 2D shapes in millimeters.
//!
//! - **Fonts:** a [`FontTable`] starts with the bundled fonts (the default `bundled-fonts`
//!   feature compiles them in, so every platform draws the same bytes) and takes more with
//!   [`FontTable::register`], such as the device's own. Each font has an id and a SHA-256, which
//!   a saved model records.
//! - **Layout:** [`FontTable::layout`] shapes with rustybuzz (the Rust port of HarfBuzz:
//!   kerning, ligatures, joining forms, right-to-left) and draws the glyphs with ttf-parser,
//!   flattening curves to [`CHORD_ERROR_MM`]. Size is the cap height in millimeters.
//! - **Shapes:** [`TextOutline::to_shape`] fills the contours with the non-zero rule, unions the
//!   glyphs and welds gaps under [`WELD_GAP_MM`]; [`thin_strokes`] finds what's too thin to
//!   print.
//! - **No panics:** bad input returns a [`TextError`], which `?` turns into a
//!   [`BuildError`](viewportkit_generators::BuildError) with a finding.
//!
//! ```
//! use viewportkit_text::{FontTable, LayoutOptions};
//!
//! let fonts = FontTable::new();
//! let options = LayoutOptions { cap_height: 14.0, ..LayoutOptions::default() };
//! let outline = fonts.layout("Emma", "pacifico", &options).unwrap();
//! let shape = outline.to_shape();
//! assert_eq!(shape.decompose().len(), 1);
//! assert!(shape.extrude(2.0).to_mesh().is_watertight());
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod bundled;
mod error;
mod fonts;
mod layout;
mod shape;

pub use error::TextError;
pub use fonts::{FontGroup, FontInfo, FontTable};
pub use layout::{
    Align, CHORD_ERROR_MM, Direction, GlyphOutline, LayoutOptions, Line, MAX_CAP_HEIGHT_MM,
    TextOutline,
};
pub use shape::{ThinPart, WELD_GAP_MM, thin_strokes, weld};
pub use viewportkit_geometry::{Rect, Shape};

/// SHA-256 of `bytes` as lower-case hex, as [`FontInfo::sha256`] gives it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    fonts::sha256_hex(bytes)
}
