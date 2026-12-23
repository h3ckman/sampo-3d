// SPDX-License-Identifier: MPL-2.0
//! PerfKit's statistics for a set of samples: n, median, p90, min, max, MAD, CV, and a bootstrap
//! 95 % interval for the median. A CV over 10 % marks the result noisy.

use serde_json::{Value, json};

/// The value at quantile `q` (0 to 1) of sorted `values`, by linear interpolation.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = q * (sorted.len() - 1) as f64;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - low as f64)
}

/// The `q` quantile (0 to 1) of `values`, unsorted, by linear interpolation: the one method every
/// figure in a run file uses.
pub fn quantile_of(values: &[f64], q: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    quantile(&sorted, q)
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    quantile(&sorted, 0.5)
}

/// The summary of `samples`, as the run file writes it; `None` for no samples.
pub fn summary(samples: &[f64]) -> Option<Value> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let mid = quantile(&sorted, 0.5);
    let mean = sorted.iter().sum::<f64>() / n as f64;
    let sd = (sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
        / n.max(2).saturating_sub(1) as f64)
        .sqrt();
    let deviations: Vec<f64> = sorted.iter().map(|v| (v - mid).abs()).collect();
    let cv = if mean != 0.0 { sd / mean } else { 0.0 };
    // A deterministic bootstrap: 1,000 resamples drawn by a fixed generator.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut medians: Vec<f64> = (0..1000)
        .map(|_| {
            let resample: Vec<f64> = (0..n)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    sorted[(seed >> 33) as usize % n]
                })
                .collect();
            median(&resample)
        })
        .collect();
    medians.sort_by(f64::total_cmp);
    Some(json!({
        "n": n,
        "median": mid,
        "p90": quantile(&sorted, 0.9),
        "min": sorted[0],
        "max": sorted[n - 1],
        "mad": median(&deviations),
        "cv": cv,
        "ci95": [quantile(&medians, 0.025), quantile(&medians, 0.975)],
        "noisy": cv > 0.10,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries_follow_the_definitions() {
        let s = summary(&[1.0, 2.0, 3.0, 4.0, 10.0]).unwrap();
        assert_eq!(s["n"], 5);
        assert_eq!(s["median"], 3.0);
        assert_eq!(s["min"], 1.0);
        assert_eq!(s["max"], 10.0);
        assert_eq!(s["mad"], 1.0);
        assert_eq!(s["noisy"], true);
        assert!(summary(&[]).is_none());
        let flat = summary(&[2.0; 4]).unwrap();
        assert_eq!(flat["cv"], 0.0);
        assert_eq!(flat["ci95"], json!([2.0, 2.0]));
    }
}
