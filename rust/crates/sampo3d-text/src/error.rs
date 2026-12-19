// SPDX-License-Identifier: MPL-2.0
//! Why text couldn't be laid out, or a font couldn't be registered.

use sampo3d_generators::{BuildError, Finding};

/// Why text couldn't be laid out or a font couldn't be registered. Nothing in this crate panics on
/// bad input: it returns one of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextError {
    /// No font in the table has this id.
    UnknownFont {
        /// The id asked for.
        id: String,
    },
    /// The bytes aren't a font this crate can draw: not TrueType or OpenType, or without outlines.
    InvalidFont {
        /// What's wrong with the bytes.
        reason: &'static str,
    },
    /// A font with this id is already in the table, or the id is empty.
    BadFontId {
        /// The id given.
        id: String,
    },
    /// The font has no glyph for these characters, each listed once in the order they appear.
    MissingGlyphs {
        /// The font's id.
        font: String,
        /// The characters it can't draw.
        characters: Vec<char>,
    },
    /// The text has nothing to draw: it's empty or only spaces and line breaks.
    EmptyText,
    /// A layout option is out of range or not a finite number; `what` names it, such as
    /// `cap_height`.
    InvalidOption {
        /// The option, such as `cap_height`.
        what: &'static str,
    },
}

impl TextError {
    /// The localization key of the finding this error becomes.
    pub fn key(&self) -> &'static str {
        match self {
            TextError::UnknownFont { .. } => "text.unknown_font",
            TextError::InvalidFont { .. } => "text.invalid_font",
            TextError::BadFontId { .. } => "text.bad_font_id",
            TextError::MissingGlyphs { .. } => "text.missing_glyphs",
            TextError::EmptyText => "text.empty",
            TextError::InvalidOption { .. } => "text.invalid_option",
        }
    }

    /// The error as an error finding, with its key and arguments: `font` (`UnknownFont`,
    /// `BadFontId`, `MissingGlyphs`), `characters` (`MissingGlyphs`, the characters as one
    /// string), `reason` (`InvalidFont`) and `what` (`InvalidOption`).
    pub fn finding(&self) -> Finding {
        let finding = Finding::error(self.key());
        match self {
            TextError::UnknownFont { id } | TextError::BadFontId { id } => {
                finding.with("font", id.as_str())
            }
            TextError::InvalidFont { reason } => finding.with("reason", *reason),
            TextError::MissingGlyphs { font, characters } => finding
                .with("font", font.as_str())
                .with("characters", characters.iter().collect::<String>()),
            TextError::EmptyText => finding,
            TextError::InvalidOption { what } => finding.with("what", *what),
        }
    }
}

impl std::fmt::Display for TextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TextError::UnknownFont { id } => write!(f, "no font with id `{id}`"),
            TextError::InvalidFont { reason } => write!(f, "not a usable font: {reason}"),
            TextError::BadFontId { id } => write!(f, "the font id `{id}` is empty or taken"),
            TextError::MissingGlyphs { font, characters } => {
                let list: String = characters.iter().collect();
                write!(f, "the font `{font}` has no glyph for: {list}")
            }
            TextError::EmptyText => write!(f, "the text is empty"),
            TextError::InvalidOption { what } => write!(f, "invalid layout option: {what}"),
        }
    }
}

impl std::error::Error for TextError {}

/// Every text error becomes `Failed` with [`TextError::finding`].
impl From<TextError> for BuildError {
    fn from(error: TextError) -> BuildError {
        BuildError::Failed {
            finding: error.finding(),
        }
    }
}
