// SPDX-License-Identifier: MPL-2.0
//! Random values objects, inside the schema and just outside it, never panic: they build or
//! come back as error findings.

mod common;

use sampo3d_generators::{BuildError, Context, Generator, SettingSpec, SettingType};
use serde_json::{Map, Value, json};

/// A small seeded generator (xorshift64*), so runs repeat exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn random_value(rng: &mut Rng, spec: &SettingSpec) -> Value {
    let (min, max) = spec.effective_range();
    let lo = min.unwrap_or(-1000.0).max(-1000.0);
    let hi = max.unwrap_or(1000.0).min(1000.0);
    match rng.below(20) {
        // Something of the wrong type.
        0 => [
            json!(null),
            json!("x"),
            json!([1]),
            json!({"a": 1}),
            json!(true),
            json!(1e300),
        ][rng.below(6) as usize]
            .clone(),
        // Just outside the range.
        1 => json!(lo - rng.unit() * 0.01 - 1e-9),
        2 => json!(hi + rng.unit() * 0.01 + 1e-9),
        // Within the schema.
        _ => match &spec.value_type {
            SettingType::Number { .. } => {
                let v = lo + (hi - lo) * rng.unit();
                match spec.step {
                    Some(step) => json!((v / step).round() * step),
                    None => json!(v),
                }
            }
            SettingType::Integer { .. } => json!((lo + ((hi - lo) * rng.unit()).round()) as i64),
            SettingType::Boolean => json!(rng.below(2) == 0),
            SettingType::String => {
                let max = spec.effective_max_length() as u64 + 2;
                let n = rng.below(max);
                let text: String = (0..n)
                    .map(|_| ['a', 'Z', ' ', 'é', '字', '😀'][rng.below(6) as usize])
                    .collect();
                json!(text)
            }
            SettingType::Enum(options) => {
                if rng.below(8) == 0 {
                    json!("not-an-option")
                } else {
                    json!(options[rng.below(options.len() as u64) as usize].value)
                }
            }
        },
    }
}

#[test]
fn random_values_never_panic() {
    let registry = common::registry();
    let specs = common::TestBox::settings();
    let mut rng = Rng(0x5EED_CAFE_F00D_0001);
    let (mut built, mut invalid) = (0, 0);
    for round in 0..3000 {
        let mut values = Map::new();
        for spec in &specs {
            if rng.below(3) != 0 {
                values.insert(spec.id.to_owned(), random_value(&mut rng, spec));
            }
        }
        if rng.below(20) == 0 {
            values.insert(format!("extra_{round}"), json!(1));
        }
        let values = Value::Object(values);
        let cx = if rng.below(2) == 0 {
            Context::default()
        } else {
            Context::from_json(&json!({"printer": {"fit_clearance": rng.unit() * 2.0}})).unwrap()
        };
        let findings = registry.check("test-box", &values, &cx);
        match registry.build("test-box", &values, &cx) {
            Ok(b) => {
                assert!(!findings.iter().any(|f| f.is_error()), "{values}");
                let stats = b.parts.stats();
                assert!(stats.watertight);
                assert!(stats.volume > 0.0);
                built += 1;
            }
            Err(BuildError::Invalid { findings: f }) => {
                assert!(f.iter().any(|f| f.is_error()));
                assert!(f.iter().all(|f| !f.key.is_empty()));
                assert_eq!(f, findings);
                invalid += 1;
            }
            Err(other) => panic!("unexpected {other:?} for {values}"),
        }
    }
    // Both sides of the schema were exercised.
    assert!(built > 100, "{built} built");
    assert!(invalid > 100, "{invalid} invalid");
}

#[test]
fn random_json_never_panics() {
    let registry = common::registry();
    let mut rng = Rng(42);
    fn any(rng: &mut Rng, depth: u32) -> Value {
        match rng.below(if depth > 2 { 5 } else { 7 }) {
            0 => Value::Null,
            1 => json!(rng.below(2) == 0),
            2 => json!(rng.unit() * 1e6 - 5e5),
            3 => json!(rng.next() as i64),
            4 => json!("width"),
            5 => Value::Array((0..rng.below(4)).map(|_| any(rng, depth + 1)).collect()),
            _ => {
                let keys = ["width", "corner", "label", "copies", "x"];
                Value::Object(
                    (0..rng.below(5))
                        .map(|_| (keys[rng.below(5) as usize].to_owned(), any(rng, depth + 1)))
                        .collect(),
                )
            }
        }
    }
    for _ in 0..2000 {
        let values = any(&mut rng, 0);
        let _ = registry.check("test-box", &values, &Context::default());
        let _ = registry.build("test-box", &values, &Context::default());
        let _ = Context::from_json(&values);
    }
}
