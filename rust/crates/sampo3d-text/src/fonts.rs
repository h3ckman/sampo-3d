// SPDX-License-Identifier: MPL-2.0
//! [`FontTable`]: the bundled fonts and any the host registers.

use std::sync::Arc;

use rustybuzz::ttf_parser::{self, Tag, name_id};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::TextError;

/// Where a font sits in the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontGroup {
    /// Heavy sans-serif letters.
    Bold,
    /// Letters with rounded ends.
    Rounded,
    /// Joined, handwritten letters.
    Script,
    /// Letters with block serifs.
    Slab,
    /// Letters with gaps, so their insides stay attached.
    Stencil,
    /// Decorative letters for headings.
    Display,
    /// Letters of one width.
    Mono,
    /// Letters made to be easy to tell apart.
    Legible,
}

/// What the table knows about a font.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontInfo {
    /// The id layouts and saved models name it by, such as `pacifico` or `inter-black`.
    pub id: String,
    /// The name to show, such as "Inter Black": for a registered font, the font's own full name.
    pub name: String,
    /// The picker group of a bundled font; `None` for a registered one.
    pub group: Option<FontGroup>,
    /// A script whose letters join, so a word prints as one piece.
    pub joins_letters: bool,
    /// Strokes so thin it needs big sizes (or thickening) to print.
    pub needs_big_sizes: bool,
    /// Compiled in, rather than registered by the host.
    pub bundled: bool,
    /// The SPDX id of a bundled font's license (`OFL-1.1`, `Apache-2.0`); `None` for a registered
    /// one.
    pub license: Option<String>,
    /// SHA-256 of the font file, lower-case hex: a saved model records it with the id.
    pub sha256: String,
}

/// One font in the table: its file and the variation it's drawn at.
#[derive(Clone)]
pub(crate) struct Font {
    pub(crate) info: FontInfo,
    pub(crate) data: FontData,
    pub(crate) variations: &'static [(&'static [u8; 4], f32)],
}

#[derive(Clone)]
pub(crate) enum FontData {
    #[cfg_attr(not(feature = "bundled-fonts"), allow(dead_code))]
    Static(&'static [u8]),
    Owned(Arc<[u8]>),
}

impl Font {
    pub(crate) fn bytes(&self) -> &[u8] {
        match &self.data {
            FontData::Static(b) => b,
            FontData::Owned(b) => b,
        }
    }

    /// The shaping face at the font's variation, or `None` if the bytes don't parse (never for a
    /// font in the table, which was checked when it went in).
    pub(crate) fn face(&self) -> Option<rustybuzz::Face<'_>> {
        let mut face = rustybuzz::Face::from_slice(self.bytes(), 0)?;
        if !self.variations.is_empty() {
            let variations: Vec<rustybuzz::Variation> = self
                .variations
                .iter()
                .map(|(tag, value)| rustybuzz::Variation {
                    tag: Tag::from_bytes(tag),
                    value: *value,
                })
                .collect();
            face.set_variations(&variations);
        }
        Some(face)
    }
}

/// The fonts layouts can use: the bundled ones (with the default `bundled-fonts` feature) and any
/// the host registers, such as the device's own fonts.
///
/// Cheap to clone: bundled fonts are compiled in and registered ones are shared.
#[derive(Clone)]
pub struct FontTable {
    fonts: Vec<Font>,
}

impl Default for FontTable {
    fn default() -> FontTable {
        FontTable::new()
    }
}

impl std::fmt::Debug for FontTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.fonts.iter().map(|font| &font.info.id))
            .finish()
    }
}

impl FontTable {
    /// The bundled fonts, in picker order (none without the `bundled-fonts` feature).
    pub fn new() -> FontTable {
        FontTable {
            fonts: crate::bundled::fonts(),
        }
    }

    /// A table with no fonts.
    pub fn empty() -> FontTable {
        FontTable { fonts: Vec::new() }
    }

    /// Adds a font file (TrueType or OpenType; the first font of a collection) under `id`. The id
    /// must be new and not empty. The font must parse and have outlines and a character map.
    pub fn register(&mut self, id: &str, bytes: Vec<u8>) -> Result<FontInfo, TextError> {
        if id.trim().is_empty() || self.font(id).is_some() {
            return Err(TextError::BadFontId { id: id.to_string() });
        }
        let name = check_font(&bytes)?;
        let info = FontInfo {
            id: id.to_string(),
            name: name.unwrap_or_else(|| id.to_string()),
            group: None,
            joins_letters: false,
            needs_big_sizes: false,
            bundled: false,
            license: None,
            sha256: sha256_hex(&bytes),
        };
        self.fonts.push(Font {
            info: info.clone(),
            data: FontData::Owned(bytes.into()),
            variations: &[],
        });
        Ok(info)
    }

    /// Every font, bundled first in picker order, then registered ones in the order they came.
    pub fn list(&self) -> Vec<FontInfo> {
        self.fonts.iter().map(|f| f.info.clone()).collect()
    }

    /// The font with this id.
    pub fn get(&self, id: &str) -> Option<FontInfo> {
        self.font(id).map(|f| f.info.clone())
    }

    /// The font file's bytes, as compiled in or registered.
    pub fn bytes(&self, id: &str) -> Option<&[u8]> {
        self.font(id).map(Font::bytes)
    }

    pub(crate) fn font(&self, id: &str) -> Option<&Font> {
        self.fonts.iter().find(|f| f.info.id == id)
    }
}

/// Checks that the bytes are a font this crate can draw; returns its full name if it has one.
fn check_font(bytes: &[u8]) -> Result<Option<String>, TextError> {
    let face = ttf_parser::Face::parse(bytes, 0).map_err(|_| TextError::InvalidFont {
        reason: "not a TrueType or OpenType font",
    })?;
    let tables = face.tables();
    if tables.glyf.is_none() && tables.cff.is_none() && tables.cff2.is_none() {
        return Err(TextError::InvalidFont {
            reason: "no glyph outlines",
        });
    }
    if tables.cmap.is_none() {
        return Err(TextError::InvalidFont {
            reason: "no character map",
        });
    }
    if face.number_of_glyphs() < 2 {
        return Err(TextError::InvalidFont {
            reason: "no glyphs",
        });
    }
    if face.units_per_em() == 0 {
        return Err(TextError::InvalidFont {
            reason: "no units per em",
        });
    }
    let name = face
        .names()
        .into_iter()
        .filter(|n| n.name_id == name_id::FULL_NAME && n.is_unicode())
        .find_map(|n| n.to_string());
    Ok(name)
}

/// SHA-256 as lower-case hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for b in Sha256::digest(bytes) {
        hex.push(char::from(HEX[usize::from(b >> 4)]));
        hex.push(char::from(HEX[usize::from(b & 0xf)]));
    }
    hex
}
