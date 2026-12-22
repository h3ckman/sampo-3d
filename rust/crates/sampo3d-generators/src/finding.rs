// SPDX-License-Identifier: MPL-2.0
//! What `check` and the values' validation report.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// How bad a finding is: an error stops the build, a warning doesn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

/// One problem with a generator's values, as a localization key and its arguments, pointing at
/// the settings it's about.
///
/// The keys the values' validation uses (each with the setting's id in `settings`):
/// `values.not_object`, `values.unknown_setting`, `values.missing`, `values.wrong_type`
/// (`expected`), `values.not_an_option` (`options`), `values.below_minimum` (`minimum`),
/// `values.above_maximum` (`maximum`), `values.off_step` (`step`), `values.too_short`
/// (`minimum`), `values.too_long` (`maximum`). The registry adds `generator.unknown` (`id`) and
/// the warning `parts.larger_than_bed` (`size`, `bed`). A generator's own keys start with its id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Severity,
    pub key: String,
    #[serde(default)]
    pub arguments: Map<String, Value>,
    /// The ids of the settings it points at; empty for the values as a whole.
    #[serde(default)]
    pub settings: Vec<String>,
}

impl Finding {
    pub fn error(key: impl Into<String>) -> Finding {
        Finding::new(Severity::Error, key)
    }

    pub fn warning(key: impl Into<String>) -> Finding {
        Finding::new(Severity::Warning, key)
    }

    fn new(severity: Severity, key: impl Into<String>) -> Finding {
        Finding {
            severity,
            key: key.into(),
            arguments: Map::new(),
            settings: Vec::new(),
        }
    }

    /// Adds an argument for the localized message.
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Finding {
        self.arguments.insert(name.to_owned(), value.into());
        self
    }

    /// Points the finding at a setting.
    pub fn about(mut self, setting: &str) -> Finding {
        self.settings.push(setting.to_owned());
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}
