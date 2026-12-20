// SPDX-License-Identifier: MPL-2.0
//! The fixed context a generator runs in: the chosen printer, the person's preferences, and a
//! cancellation flag.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::BuildError;

/// The context values a setting's `x-default-from` may name. The list is fixed by the settings
/// standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextKey {
    PrinterBed,
    PrinterNozzle,
    PrinterFitClearance,
    PrinterLayerHeight,
    PreferencesMaterial,
}

impl ContextKey {
    pub const ALL: [ContextKey; 5] = [
        ContextKey::PrinterBed,
        ContextKey::PrinterNozzle,
        ContextKey::PrinterFitClearance,
        ContextKey::PrinterLayerHeight,
        ContextKey::PreferencesMaterial,
    ];

    /// The key as manifests write it, such as `printer.fit_clearance`.
    pub fn as_str(self) -> &'static str {
        match self {
            ContextKey::PrinterBed => "printer.bed",
            ContextKey::PrinterNozzle => "printer.nozzle",
            ContextKey::PrinterFitClearance => "printer.fit_clearance",
            ContextKey::PrinterLayerHeight => "printer.layer_height",
            ContextKey::PreferencesMaterial => "preferences.material",
        }
    }

    pub fn parse(key: &str) -> Option<ContextKey> {
        ContextKey::ALL.into_iter().find(|k| k.as_str() == key)
    }
}

/// The printer's build volume in millimeters.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

/// The chosen printer; every value is optional (no printer chosen).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Printer {
    pub bed: Option<Bed>,
    /// Nozzle diameter, millimeters.
    pub nozzle: Option<f64>,
    /// The clearance the person's fit test found, millimeters.
    pub fit_clearance: Option<f64>,
    /// Millimeters.
    pub layer_height: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The default material, such as `PLA`.
    pub material: Option<String>,
}

/// A flag a caller sets to stop a build; builds poll it through [`Context::checkpoint`].
#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn new() -> CancelFlag {
        CancelFlag::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a generator knows besides its values. It crosses as JSON
/// (`{"printer": {"bed": {"width": …, "depth": …, "height": …}, "nozzle": …,
/// "fit_clearance": …, "layer_height": …}, "preferences": {"material": …}}`); unknown keys are
/// ignored. The cancellation flag is set from code, not JSON.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Context {
    pub printer: Printer,
    pub preferences: Preferences,
    #[serde(skip)]
    cancel: CancelFlag,
}

impl Context {
    /// A context for this printer and these preferences, never cancelled.
    pub fn new(printer: Printer, preferences: Preferences) -> Context {
        Context {
            printer,
            preferences,
            cancel: CancelFlag::default(),
        }
    }

    /// Reads a context from JSON; `null` is the empty context.
    pub fn from_json(value: &Value) -> Result<Context, serde_json::Error> {
        if value.is_null() {
            return Ok(Context::default());
        }
        Context::deserialize(value)
    }

    /// The same context, cancelled by `flag`.
    pub fn with_cancel(mut self, flag: CancelFlag) -> Context {
        self.cancel = flag;
        self
    }

    pub fn cancel_flag(&self) -> &CancelFlag {
        &self.cancel
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// `Err(BuildError::Cancelled)` once the flag is set; a build calls it between steps.
    pub fn checkpoint(&self) -> Result<(), BuildError> {
        if self.is_cancelled() {
            Err(BuildError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// A context value as JSON, or `None` when it isn't known.
    pub fn value(&self, key: ContextKey) -> Option<Value> {
        match key {
            ContextKey::PrinterBed => self.printer.bed.and_then(|b| serde_json::to_value(b).ok()),
            ContextKey::PrinterNozzle => self.printer.nozzle.map(Value::from),
            ContextKey::PrinterFitClearance => self.printer.fit_clearance.map(Value::from),
            ContextKey::PrinterLayerHeight => self.printer.layer_height.map(Value::from),
            ContextKey::PreferencesMaterial => self.preferences.material.clone().map(Value::from),
        }
    }
}
