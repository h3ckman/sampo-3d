// SPDX-License-Identifier: MPL-2.0
//! Random values objects for every shipped generator, inside the schema and just outside it,
//! never panic: they build or come back as error findings. The same harness as
//! sampo3d-generators' `fuzz_values`, over the catalog.

use sampo3d_catalog::{
    BasicShape, Block, BoxWithLid, Keychain, NamePlate, RoundHolder, Spacer, registry,
};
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
        0 => [
            json!(null),
            json!("x"),
            json!([1]),
            json!({"a": 1}),
            json!(true),
            json!(1e300),
        ][rng.below(6) as usize]
            .clone(),
        1 => json!(lo - rng.unit() * 0.01 - 1e-9),
        2 => json!(hi + rng.unit() * 0.01 + 1e-9),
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
            SettingType::String if spec.kind == Some("font") => {
                let fonts = [
                    "fredoka-bold",
                    "pacifico",
                    "great-vibes",
                    "inter-black",
                    "nope",
                ];
                json!(fonts[rng.below(fonts.len() as u64) as usize])
            }
            SettingType::String => {
                let max = spec.effective_max_length() as u64 + 2;
                let n = rng.below(max);
                let text: String = (0..n)
                    .map(|_| {
                        // Controls, a soft hyphen and a zero-width space draw nothing; a line
                        // break, rarer, is an error of its own.
                        if rng.below(60) == 0 {
                            return '\n';
                        }
                        [
                            'a', 'Z', ' ', 'i', 'é', '字', '😀', 'W', '\u{0007}', '\u{00AD}',
                            '\u{200B}',
                        ][rng.below(11) as usize]
                    })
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

/// `pieces`: how many pieces every build makes.
fn fuzz(
    id: &str,
    specs: &[SettingSpec],
    pieces: usize,
    seed: u64,
    rounds: usize,
) -> (usize, usize) {
    let registry = registry();
    let mut rng = Rng(seed);
    let (mut built, mut invalid) = (0, 0);
    for round in 0..rounds {
        let mut values = Map::new();
        for spec in specs {
            if rng.below(3) != 0 {
                values.insert(spec.id.to_owned(), random_value(&mut rng, spec));
            }
        }
        if rng.below(20) == 0 {
            values.insert(format!("extra_{round}"), json!(1));
        }
        let values = Value::Object(values);
        let cx = Context::default();
        let findings = registry.check(id, &values, &cx);
        match registry.build(id, &values, &cx) {
            Ok(b) => {
                assert!(!findings.iter().any(|f| f.is_error()), "{values}");
                let stats = b.parts.stats();
                assert!(stats.watertight, "{values}");
                assert_eq!(stats.pieces, pieces, "{values}");
                built += 1;
            }
            Err(BuildError::Invalid { findings: f }) => {
                assert!(f.iter().any(|f| f.is_error()), "{values}");
                assert_eq!(f, findings);
                invalid += 1;
            }
            Err(other) => panic!("unexpected {other:?} for {values}"),
        }
    }
    (built, invalid)
}

#[test]
fn random_keychain_values_never_panic() {
    let (built, invalid) = fuzz("text-keychain", &Keychain::settings(), 1, 0x5EED_0001, 300);
    assert!(
        built > 30 && invalid > 30,
        "{built} built, {invalid} invalid"
    );
}

#[test]
fn random_name_plate_values_never_panic() {
    let (built, invalid) = fuzz("name-plate", &NamePlate::settings(), 1, 0x5EED_0002, 300);
    assert!(
        built > 30 && invalid > 30,
        "{built} built, {invalid} invalid"
    );
}

#[test]
fn random_part_values_never_panic() {
    for (seed, id, specs, pieces) in [
        (0x5EED_0003, "spacer", Spacer::settings(), 1),
        (0x5EED_0004, "round-holder", RoundHolder::settings(), 1),
        (0x5EED_0005, "box-with-lid", BoxWithLid::settings(), 2),
        (0x5EED_0006, "block", Block::settings(), 1),
        (0x5EED_0007, "basic-shape", BasicShape::settings(), 1),
    ] {
        let (built, invalid) = fuzz(id, &specs, pieces, seed, 300);
        assert!(
            built > 30 && invalid > 30,
            "{id}: {built} built, {invalid} invalid"
        );
    }
}
