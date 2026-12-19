// SPDX-License-Identifier: MPL-2.0
//! The process-wide font table: the bundled fonts and any the host registers.

use std::sync::{OnceLock, RwLock};

use sampo3d_generators::Finding;
use sampo3d_text::{FontInfo, FontTable};

fn table() -> &'static RwLock<FontTable> {
    static TABLE: OnceLock<RwLock<FontTable>> = OnceLock::new();
    TABLE.get_or_init(|| RwLock::new(FontTable::new()))
}

/// Runs `f` with the font table, read-locked. A panic in another holder doesn't poison it: the
/// table only ever gains whole fonts.
pub fn with_fonts<T>(f: impl FnOnce(&FontTable) -> T) -> T {
    let guard = table().read().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

/// Every font: the bundled ones in picker order, then the registered ones in the order they came.
pub fn fonts() -> Vec<FontInfo> {
    with_fonts(FontTable::list)
}

/// What every registered font's id starts with, so a bundled font added later never takes the id
/// of a device font an old saved model names.
pub const DEVICE_FONT_PREFIX: &str = "device-";

/// The longest id a registered font may have, in characters.
pub const MAX_FONT_ID_LENGTH: usize = 200;

/// Adds a font file (TrueType or OpenType), such as one of the device's own fonts, so a text
/// generator's `font` setting can name it. The id starts with [`DEVICE_FONT_PREFIX`] and
/// something after it, has at most [`MAX_FONT_ID_LENGTH`] characters, and is new; the font must
/// have outlines and a character map.
///
/// Refused with an error finding about `font`: `text.bad_font_id` (`font`, and `reason`:
/// `not_device` without the prefix, `too_long`, or `taken` for an id already in the table) or
/// `text.invalid_font` (`reason`).
pub fn register_font(id: &str, bytes: Vec<u8>) -> Result<FontInfo, Finding> {
    let bad = |reason: &str| {
        Err(Finding::error("text.bad_font_id")
            .with("font", id)
            .with("reason", reason)
            .about("font"))
    };
    if id.len() <= DEVICE_FONT_PREFIX.len() || !id.starts_with(DEVICE_FONT_PREFIX) {
        return bad("not_device");
    }
    if id.chars().count() > MAX_FONT_ID_LENGTH {
        return bad("too_long");
    }
    let mut guard = table().write().unwrap_or_else(|e| e.into_inner());
    if guard.get(id).is_some() {
        return bad("taken");
    }
    guard
        .register(id, bytes)
        .map_err(|e| e.finding().about("font"))
}
