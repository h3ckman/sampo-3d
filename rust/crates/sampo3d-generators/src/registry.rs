// SPDX-License-Identifier: MPL-2.0
//! The registry: every generator by id, called with JSON values.

use serde_json::Value;

use crate::context::Context;
use crate::finding::Finding;
use crate::manifest;
use crate::parts::{BuildError, Built};
use crate::{Build, Generator};

struct Entry {
    id: &'static str,
    manifest: fn() -> Value,
    lint: fn() -> Vec<String>,
    resolve: fn(&Value, &Context) -> Result<Value, Vec<Finding>>,
    check: fn(&Value, &Context) -> Vec<Finding>,
    build: fn(&Value, &Context) -> Result<Built, BuildError>,
}

/// A generator with this id is already registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateGenerator(pub &'static str);

impl std::fmt::Display for DuplicateGenerator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a generator {} is already registered", self.0)
    }
}

impl std::error::Error for DuplicateGenerator {}

/// Generators by id, in the order registered.
#[derive(Default)]
pub struct Registry {
    entries: Vec<Entry>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    pub fn register<G: Generator + Build>(&mut self) -> Result<(), DuplicateGenerator> {
        let id = G::info().id;
        if self.entries.iter().any(|e| e.id == id) {
            return Err(DuplicateGenerator(id));
        }
        self.entries.push(Entry {
            id,
            manifest: G::manifest,
            lint: lint_entry::<G>,
            resolve: resolve_entry::<G>,
            check: check_entry::<G>,
            build: build_entry::<G>,
        });
        Ok(())
    }

    pub fn ids(&self) -> Vec<&'static str> {
        self.entries.iter().map(|e| e.id).collect()
    }

    fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Every generator's manifest.
    pub fn all(&self) -> Vec<Value> {
        self.entries.iter().map(|e| (e.manifest)()).collect()
    }

    pub fn manifest(&self, id: &str) -> Option<Value> {
        self.entry(id).map(|e| (e.manifest)())
    }

    /// Every registered generator's [`manifest::lint`] problems.
    pub fn lint(&self) -> Vec<String> {
        self.entries.iter().flat_map(|e| (e.lint)()).collect()
    }

    /// The values filled from the context and defaults, or the errors in them.
    pub fn resolve(&self, id: &str, values: &Value, cx: &Context) -> Result<Value, Vec<Finding>> {
        match self.entry(id) {
            Some(e) => (e.resolve)(values, cx),
            None => Err(vec![unknown(id)]),
        }
    }

    /// The findings for these values: the values' own errors, or else the generator's check.
    pub fn check(&self, id: &str, values: &Value, cx: &Context) -> Vec<Finding> {
        match self.entry(id) {
            Some(e) => (e.check)(values, cx),
            None => vec![unknown(id)],
        }
    }

    /// Checks the values and builds the parts. Errors in the values or the check come back as
    /// [`BuildError::Invalid`]; warnings travel with the parts, with
    /// `parts.larger_than_bed` added when the parts don't fit the context's bed.
    pub fn build(&self, id: &str, values: &Value, cx: &Context) -> Result<Built, BuildError> {
        match self.entry(id) {
            Some(e) => (e.build)(values, cx),
            None => Err(BuildError::UnknownGenerator { id: id.to_owned() }),
        }
    }
}

fn unknown(id: &str) -> Finding {
    Finding::error("generator.unknown").with("id", id)
}

fn lint_entry<G: Generator>() -> Vec<String> {
    manifest::lint(&G::info(), &G::settings())
}

fn resolve_entry<G: Generator>(values: &Value, cx: &Context) -> Result<Value, Vec<Finding>> {
    G::from_values(values, cx).map(|g| g.to_values())
}

fn check_entry<G: Generator + Build>(values: &Value, cx: &Context) -> Vec<Finding> {
    match G::from_values(values, cx) {
        Ok(g) => g.check(cx),
        Err(findings) => findings,
    }
}

fn build_entry<G: Generator + Build>(values: &Value, cx: &Context) -> Result<Built, BuildError> {
    cx.checkpoint()?;
    let generator =
        G::from_values(values, cx).map_err(|findings| BuildError::Invalid { findings })?;
    let mut findings = generator.check(cx);
    if findings.iter().any(Finding::is_error) {
        return Err(BuildError::Invalid { findings });
    }
    cx.checkpoint()?;
    let parts = generator.build(cx)?;
    cx.checkpoint()?;
    if let (Some(bed), Some(bounds)) = (cx.printer.bed, parts.stats().bounds) {
        let size = bounds.size();
        let fits = |a: f32, b: f32, c: f32| {
            (a as f64) <= bed.width && (b as f64) <= bed.depth && (c as f64) <= bed.height
        };
        if !fits(size[0], size[1], size[2]) && !fits(size[1], size[0], size[2]) {
            findings.push(
                Finding::warning("parts.larger_than_bed")
                    .with("size", size.iter().map(|&s| s as f64).collect::<Vec<_>>())
                    .with("bed", vec![bed.width, bed.depth, bed.height]),
            );
        }
    }
    Ok(Built {
        parts,
        findings,
        values: generator.to_values(),
    })
}
