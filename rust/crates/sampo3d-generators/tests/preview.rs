// SPDX-License-Identifier: MPL-2.0
//! The preview (h3ckman/sampo-3d#84): one call checks once and returns its findings with what to
//! draw, a generator without a preview falls back to its exact build and says so, and a preview
//! keeps a build's findings, bounds and bed-fit warning.

mod common;

use std::cell::Cell;

use common::TestBox;
use sampo3d_generators::{
    Bed, Build, BuildError, Context, Finding, Generator, Mesh, Parts, Preview, PreviewPart,
    Printer, Registry,
};
use serde_json::json;

thread_local! {
    /// How many times `Stack::check` ran on this thread: each test runs on its own thread.
    static CHECKS: Cell<usize> = const { Cell::new(0) };
}

fn checks() -> usize {
    CHECKS.with(Cell::get)
}

/// Overlapping boxes, joined by its build and drawn separately by its preview.
#[derive(Clone, Debug, PartialEq, Generator)]
#[generator(
    id = "test-stack",
    version = 1,
    core = "1.0",
    title = "Test Stack",
    category = "test",
    keywords = ["stack", "test"],
    group(id = "size", title = "Size"),
    output(id = "stack", title = "Stack")
)]
struct Stack {
    /// Edge of each box.
    #[setting(group = "size", unit = "mm", range = 1.0..=300.0, default = 10.0)]
    size: f64,
    /// How many boxes, each overlapping the last by half.
    #[setting(group = "size", range = 1..=8, default = 3)]
    boxes: u32,
    /// Cancels the call's context from inside the check, as a cancel landing mid-call does.
    #[setting(group = "size", default = false)]
    cancel_in_check: bool,
}

impl Stack {
    fn boxes(&self) -> Vec<Mesh> {
        let s = self.size as f32;
        (0..self.boxes)
            .map(|i| {
                let x = i as f32 * s / 2.0;
                Mesh::axis_box([x, 0.0, 0.0], [x + s, s, s])
            })
            .collect()
    }
}

impl Build for Stack {
    fn check(&self, cx: &Context) -> Vec<Finding> {
        CHECKS.with(|c| c.set(c.get() + 1));
        if self.cancel_in_check {
            cx.cancel_flag().cancel();
        }
        if self.size > 250.0 {
            return vec![Finding::warning("test-stack.large").about("size")];
        }
        Vec::new()
    }

    fn build(&self, cx: &Context) -> Result<Parts, BuildError> {
        cx.checkpoint()?;
        // Stands in for a union: one mesh around all the boxes.
        let s = self.size as f32;
        let length = s + (self.boxes - 1) as f32 * s / 2.0;
        Ok(Parts::one(
            "stack",
            Mesh::axis_box([0.0; 3], [length, s, s]),
        ))
    }

    fn preview(&self, cx: &Context) -> Result<Preview, BuildError> {
        cx.checkpoint()?;
        let boxes = self.boxes();
        Ok(Preview::Separate(vec![PreviewPart::new("stack", &boxes)]))
    }
}

fn registry() -> Registry {
    let mut registry = common::registry();
    registry.register::<Stack>().expect("one test-stack");
    registry
}

fn bed(width: f64) -> Context {
    Context::new(
        Printer {
            bed: Some(Bed {
                width,
                depth: width,
                height: width,
            }),
            ..Printer::default()
        },
        Default::default(),
    )
}

#[test]
fn a_preview_and_a_build_each_check_once() {
    let registry = registry();
    let cx = Context::default();
    let before = checks();
    registry.preview("test-stack", &json!({}), &cx).unwrap();
    assert_eq!(checks(), before + 1, "one preview, one check");
    registry.build("test-stack", &json!({}), &cx).unwrap();
    assert_eq!(checks(), before + 2, "one build, one check");
}

#[test]
fn a_separate_preview_keeps_the_builds_findings_bounds_and_bed_warning() {
    let registry = registry();
    for (values, cx) in [
        (json!({}), Context::default()),
        (json!({"size": 260}), Context::default()),
        (json!({"boxes": 8}), bed(30.0)),
        (json!({"boxes": 2}), bed(30.0)),
    ] {
        let previewed = registry.preview("test-stack", &values, &cx).unwrap();
        let built = registry.build("test-stack", &values, &cx).unwrap();
        let Preview::Separate(parts) = &previewed.preview else {
            panic!("{values}: not a separate preview");
        };
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].id, "stack");
        assert_eq!(previewed.findings, built.findings, "{values}");
        assert_eq!(previewed.bounds, built.parts.stats().bounds, "{values}");
        assert_eq!(previewed.values, built.values);
    }
    let large = registry
        .preview("test-stack", &json!({"boxes": 8}), &bed(30.0))
        .unwrap();
    assert_eq!(large.findings[0].key, "parts.larger_than_bed");
}

#[test]
fn without_a_preview_the_exact_build_is_drawn_and_says_so() {
    let registry = registry();
    let values = json!({"copies": 3, "clearance": 0.8});
    let cx = Context::default();
    let previewed = registry.preview("test-box", &values, &cx).unwrap();
    let built = registry.build("test-box", &values, &cx).unwrap();
    assert_eq!(previewed.preview, Preview::Exact(built.parts.clone()));
    assert_eq!(previewed.findings, built.findings);
    assert_eq!(previewed.bounds, built.parts.stats().bounds);
    // The trait's default, called directly.
    let generator = TestBox::from_values(&values, &cx).unwrap();
    assert_eq!(generator.preview(&cx), Ok(Preview::Exact(built.parts)));
}

#[test]
fn errors_stop_a_preview_as_they_stop_a_build() {
    let registry = registry();
    let cx = Context::default();
    let bad_value = json!({"boxes": 0});
    assert!(matches!(
        registry.preview("test-stack", &bad_value, &cx),
        Err(BuildError::Invalid { .. })
    ));
    let failing_check = json!({"corner": "rounded", "radius": 5.0, "depth": 8});
    assert_eq!(
        registry.preview("test-box", &failing_check, &cx),
        registry
            .build("test-box", &failing_check, &cx)
            .map(|_| unreachable!())
    );
    assert_eq!(
        registry.preview("nope", &json!({}), &cx),
        Err(BuildError::UnknownGenerator { id: "nope".into() })
    );
}

#[test]
fn a_cancel_mid_call_stops_a_preview() {
    let registry = registry();
    let values = json!({"cancel_in_check": true});
    let cx = Context::default().with_cancel(Default::default());
    assert_eq!(
        registry.preview("test-stack", &values, &cx),
        Err(BuildError::Cancelled)
    );
    let cancelled = Context::default().with_cancel(Default::default());
    cancelled.cancel_flag().cancel();
    let generator = Stack::from_values(&json!({}), &cancelled).unwrap();
    assert_eq!(generator.preview(&cancelled), Err(BuildError::Cancelled));
}

#[test]
fn the_same_values_give_the_same_preview() {
    let registry = registry();
    let a = registry.preview("test-stack", &json!({"boxes": 5}), &Context::default());
    let b = registry.preview("test-stack", &json!({"boxes": 5}), &Context::default());
    assert_eq!(a, b);
}
