// SPDX-License-Identifier: MPL-2.0
//! `MeshRecipe` format 1 replayed by the core: forge-ios MeshKit's `RecipeTests` and its spec
//! example (`fixtures/mesh-recipe.json`, copied unchanged from forge-ios
//! `spec/examples/mesh-recipe.json` at commit `56930436`).

mod common;

use common::*;
use sampo3d_mesh::{
    Axis, Mesh, Operation, Plane, Recipe, RecipeError, RepairOptions, ScaleReference, SourceUnits,
};

/// MeshKit's `PrintableScan` steps, which stay in the app: convert, repair, decimate to the
/// budget, then the person's cut (with a repair that keeps every piece), scale and centering.
fn preparation(source: &Mesh, budget: usize) -> Vec<Operation> {
    let mut steps = vec![
        Operation::ConvertUnits {
            units: SourceUnits::OBJECT_CAPTURE,
        },
        Operation::Repair {
            options: RepairOptions::default(),
        },
    ];
    let prepared = Recipe::new(steps.clone()).apply(source).unwrap();
    if prepared.triangle_count() > budget {
        steps.push(Operation::Decimate {
            target_triangles: budget,
        });
    }
    steps
}

fn finishing(cut: Plane, factor: f64, reference: Option<ScaleReference>) -> Vec<Operation> {
    let mut steps = vec![
        Operation::PlaneCut {
            plane: cut,
            suggested: true,
        },
        Operation::Repair {
            options: RepairOptions {
                weld_tolerance: 0.001,
                minimum_component_share: 0.0,
                fill_holes: true,
            },
        },
    ];
    if factor != 1.0 {
        steps.push(Operation::Scale { factor, reference });
    }
    steps.push(Operation::CenterOnBed);
    steps
}

/// `RecipeTests.pipelineAndReplay`, as the app runs it: the scan is prepared once (rounded to
/// `f32`, as the app keeps it), the person's choices are applied to the prepared mesh (step by
/// step, each call rounding to `f32`, as the Swift API does), and the saved recipe, replayed from
/// the source in one go, must land on the same mesh.
#[test]
fn a_scan_becomes_printable_and_its_recipe_replays_to_the_same_mesh() {
    // A sphere in meters, Y up, with seams split and its bottom open, like a scan.
    let source = mapped(&sphere(0.02, [0.0; 3], 30, 60), |p| [p[0], p[2], -p[1]]);
    let source = split(&punching(&source, |c| c[1] < -0.018));

    // Prepared once.
    let prep = preparation(&source, 2_000);
    let prepared = Recipe::new(prep.clone()).apply(&source).unwrap();
    assert!(prepared.health().is_watertight());
    assert!(prepared.triangle_count() <= 2_000);
    let cut = prepared.suggested_base(0.2, 0.01);
    // The choices, on the prepared mesh, one call at a time.
    let keep_pieces = RepairOptions {
        weld_tolerance: 0.001,
        minimum_component_share: 0.0,
        fill_holes: true,
    };
    let unscaled = prepared
        .cut(&cut)
        .0
        .repaired(&keep_pieces)
        .0
        .centered_on_bed();
    let factor = unscaled.scale_factor(41.0, Axis::X).unwrap();
    let finished = prepared
        .cut(&cut)
        .0
        .repaired(&keep_pieces)
        .0
        .scaled(factor)
        .centered_on_bed();
    assert!(finished.health().is_watertight());
    assert!(near(size(&finished)[0], 41.0, UM));
    assert!(near(bounds(&finished).0[2], 0.0, 1e-9));
    // The same choices as one recipe on the prepared mesh.
    let reference = ScaleReference {
        axis: Axis::X,
        target_mm: 41.0,
        dimension: None,
        source: Some("typed".into()),
    };
    let staged = Recipe::new(finishing(cut, factor, Some(reference.clone())))
        .apply(&prepared)
        .unwrap();

    // The saved recipe: every step, from the source.
    let mut steps = prep;
    steps.extend(finishing(cut, factor, Some(reference)));
    let recipe = Recipe::new(steps);
    let json = serde_json::to_string(&recipe).unwrap();
    let decoded: Recipe = serde_json::from_str(&json).unwrap();
    let names: Vec<&str> = decoded.operations.iter().map(Operation::name).collect();
    assert_eq!(
        names,
        [
            "convertUnits",
            "repair",
            "decimate",
            "planeCut",
            "repair",
            "scale",
            "centerOnBed"
        ]
    );
    let replayed = decoded.apply(&source).unwrap();
    for (how, made) in [("step by step", &finished), ("staged recipe", &staged)] {
        assert_eq!(replayed.triangle_count(), made.triangle_count(), "{how}");
        let (v, w) = (replayed.signed_volume(), made.signed_volume());
        assert!((v - w).abs() <= 1e-6 * w, "{how}: replayed {v}, made {w}");
        let ((lo, hi), (mlo, mhi)) = (bounds(&replayed), bounds(made));
        for k in 0..3 {
            assert!(
                near(lo[k], mlo[k], UM) && near(hi[k], mhi[k], UM),
                "{how}: bounds"
            );
        }
    }
}

/// `RecipeTests.unknownOperation`
#[test]
fn unknown_operations_are_refused_not_skipped() {
    let refused = serde_json::from_str::<Operation>(r#"{"op":"smooth","iterations":3}"#);
    assert!(refused.is_err());
}

/// `recipeExampleDecodes`
#[test]
fn the_spec_example_decodes_and_replays() {
    let text = include_str!("fixtures/mesh-recipe.json");
    let recipe: Recipe = serde_json::from_str(text).unwrap();
    let names: Vec<&str> = recipe.operations.iter().map(Operation::name).collect();
    assert_eq!(
        names,
        [
            "convertUnits",
            "repair",
            "planeCut",
            "repair",
            "scale",
            "centerOnBed"
        ]
    );
    // A 30 mm ball in meters, Y up, standing on its pole.
    let source = mapped(&ball(0.015), |p| [p[0], p[2], -p[1]]);
    let m = recipe.apply(&source).unwrap();
    assert!(m.health().is_watertight());
    assert!(near(bounds(&m).0[2], 0.0, 1e-9));
    // Written back, the steps read the same.
    let again: Recipe = serde_json::from_str(&serde_json::to_string(&recipe).unwrap()).unwrap();
    assert_eq!(again, recipe);
    // The scale step's reference keeps its fields.
    let Operation::Scale {
        reference: Some(r), ..
    } = &recipe.operations[4]
    else {
        panic!("a scale with a reference");
    };
    assert_eq!(r.axis, Axis::X);
    assert_eq!(r.target_mm, 42.1);
    assert_eq!(r.source.as_deref(), Some("typed"));
}

#[test]
fn recipes_this_core_cant_replay_say_why() {
    let source = ten();
    let newer = Recipe {
        format: 2,
        operations: vec![],
    };
    assert_eq!(newer.apply(&source), Err(RecipeError::UnsupportedFormat(2)));
    let zero = Recipe::new(vec![Operation::Scale {
        factor: 0.0,
        reference: None,
    }]);
    assert!(matches!(
        zero.apply(&source),
        Err(RecipeError::BadValue { op: "scale", .. })
    ));
    let flat: Result<Recipe, _> = serde_json::from_str(
        r#"{"format":1,"operations":[{"op":"planeCut","plane":{"point":[0,0,0],"normal":[0,0,0]}}]}"#,
    );
    assert!(flat.is_err(), "a plane needs a normal");
    // A valid recipe that pushes positions past f64's range, then repairs: an error-free
    // replay or an error, never a panic.
    let huge = Recipe::new(vec![
        Operation::Scale {
            factor: 1e300,
            reference: None,
        },
        Operation::Scale {
            factor: 1e300,
            reference: None,
        },
        Operation::Repair {
            options: RepairOptions::default(),
        },
        Operation::PlaneCut {
            plane: Plane::horizontal(1.0),
            suggested: false,
        },
        Operation::Decimate {
            target_triangles: 4,
        },
    ]);
    let _ = huge.apply(&source);
    let cancelled = Recipe::new(vec![Operation::CenterOnBed]).apply_until(&source, &|| true);
    assert_eq!(cancelled, Err(RecipeError::Cancelled));
}
