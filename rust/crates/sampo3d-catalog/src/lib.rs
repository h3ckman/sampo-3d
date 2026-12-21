// SPDX-License-Identifier: MPL-2.0
//! The generators the core ships, and the font table the text generators read.
//!
//! - [`registry`] holds every shipped generator: `text-keychain` (Name Keychain), `name-plate`
//!   (Name Plate), and the parts that replace the app's hand-made meshes: `spacer` (Spacer),
//!   `round-holder` (Round Holder), `box-with-lid` (Box with Lid), `block` (Block) and
//!   `basic-shape` (Basic Shape). Their manifests are committed in `manifests/<id>.json`, and a
//!   test fails when the code and the files drift apart.
//! - [`fonts`] and [`register_font`] are the process-wide font table: the bundled fonts, plus any
//!   the host adds (the device's own fonts). A text generator's `font` setting names an id in it.
//!
//!
//! **Finding keys.** Besides the core's own (`values.*`, `generator.unknown`,
//! `parts.larger_than_bed`), the text generators share the `text.*` namespace, so one localized
//! message serves every generator that sets text:
//! - `text.multiple_lines` (error): the text has a line break; v1 text is one line.
//! - `text.unknown_font` (error, `font`): no font in the table has the `font` setting's id.
//! - `text.missing_glyphs` (error, `font`, `characters`): the font can't draw these characters.
//! - `text.empty` (error): the text draws nothing (spaces, controls or zero-width characters).
//! - `text.thin_strokes` (warning, `min_stroke`, `clusters`, `characters`): strokes thinner than
//!   [`min_stroke`] millimeters, in the glyphs at these character indices.
//! - `text.bad_font_id` and `text.invalid_font`: [`register_font`] refused a font.
//!
//! A generator's own keys start with its id, such as `name-plate.cut_too_deep`:
//! - `spacer.hole_too_wide` (error, `maximum`, `smaller_by`): the hole leaves less than
//!   [`MIN_SPACER_WALL`] of the outside diameter.
//! - `round-holder.too_shallow` (error, `minimum`): the cup is less than its floor plus
//!   [`MIN_HOLDER_DEPTH`] tall.
//! - `box-with-lid.no_room_for_lip` (error, `minimum`, `lip`): the inside is too small for the
//!   lid's lip, [`LIP_THICKNESS`] on each side within the clearance.
//! - `basic-shape.hole_too_wide` (error, `maximum`, `smaller_by`): a tube's hole leaves less than
//!   [`MIN_TUBE_WALL`] of its outside diameter.
//!
//! ```
//! use sampo3d_catalog::registry;
//! use sampo3d_generators::Context;
//!
//! let built = registry()
//!     .build("text-keychain", &serde_json::json!({"text": "Mia"}), &Context::default())
//!     .unwrap();
//! let stats = built.parts.stats();
//! assert!(stats.watertight);
//! assert_eq!(stats.pieces, 1);
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod basic_shape;
mod block;
mod box_with_lid;
mod font_table;
mod keychain;
mod name_plate;
mod round_holder;
mod spacer;
mod text;

pub use basic_shape::{BasicShape, MIN_TUBE_WALL, ShapeKind};
pub use block::Block;
pub use box_with_lid::{BoxWithLid, LID_GAP, LIP_THICKNESS, MAX_LIP_HEIGHT};
pub use font_table::{DEVICE_FONT_PREFIX, MAX_FONT_ID_LENGTH, fonts, register_font, with_fonts};
pub use keychain::{Keychain, RingSide};
pub use name_plate::{NamePlate, PlateShape, TextStyle};
pub use round_holder::{MIN_HOLDER_DEPTH, RoundHolder};
pub use sampo3d_text::FontInfo;
pub use spacer::{MIN_SPACER_WALL, Spacer};
pub use text::{min_stroke, plate_outline};

use sampo3d_generators::Registry;

/// Every shipped generator, in shelf order.
pub fn registry() -> Registry {
    let mut registry = Registry::new();
    // Distinct ids in a fresh registry: these can't collide.
    let _ = registry.register::<Keychain>();
    let _ = registry.register::<NamePlate>();
    let _ = registry.register::<Spacer>();
    let _ = registry.register::<RoundHolder>();
    let _ = registry.register::<BoxWithLid>();
    let _ = registry.register::<Block>();
    let _ = registry.register::<BasicShape>();
    registry
}
