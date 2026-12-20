// SPDX-License-Identifier: MPL-2.0
//! A cancelled context stops a long chain of booleans.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use sampo3d_generators::{BuildError, CancelFlag, Context};
use sampo3d_geometry::Solid;

/// Overlapping spheres in a row: every neighbour needs a real boolean.
fn spheres(count: usize) -> Vec<Solid> {
    (0..count)
        .map(|k| Solid::sphere_segments(2.0, 48).translate([k as f64 * 1.5, 0.0, 0.0]))
        .collect()
}

/// A chain of booleans, one at a time, with a checkpoint between each.
fn chain(solids: &[Solid], cx: &Context) -> Result<Solid, BuildError> {
    let mut joined = Solid::empty();
    for s in solids {
        cx.checkpoint()?;
        joined = joined.union(s);
    }
    Ok(joined.check()?)
}

#[test]
fn a_cancelled_context_stops_before_any_work() {
    let flag = CancelFlag::new();
    flag.cancel();
    let cx = Context::default().with_cancel(flag);
    let solids = spheres(4);
    assert_eq!(
        Solid::union_all_checked(&solids, &cx).unwrap_err(),
        BuildError::Cancelled
    );
    assert_eq!(
        Solid::cube([1.0; 3])
            .difference_all_checked(&solids, &cx)
            .unwrap_err(),
        BuildError::Cancelled
    );
    assert_eq!(chain(&solids, &cx).unwrap_err(), BuildError::Cancelled);
}

#[test]
fn an_uncancelled_context_builds() {
    let solids = spheres(6);
    let cx = Context::default();
    let checked = Solid::union_all_checked(&solids, &cx).unwrap();
    let plain = Solid::union_all(&solids);
    assert!((checked.volume() - plain.volume()).abs() < 1e-9);
    assert_eq!(checked.piece_count(), 1);
}

/// How many times [`cancel_midway`] tries before it fails: a busy machine can stall one try,
/// but a cancel that isn't seen inside the run fails every one.
const TRIES: usize = 3;

/// Cancels from another thread a tenth of the way through and checks the run stopped well before
/// its end, so the cancel was seen inside the run, not only by a checkpoint after it.
///
/// Each try times an uncancelled run right before its cancelled one, so both see the same load,
/// and passes when the cancelled run stopped within 60% of it. A run whose cancel is only seen
/// at the end takes the whole time on every try.
fn cancel_midway(run: impl Fn(&Context) -> Result<Solid, BuildError>) {
    run(&Context::default()).expect("warm-up");
    let mut tries = Vec::new();
    for _ in 0..TRIES {
        let full = {
            let start = Instant::now();
            run(&Context::default()).expect("uncancelled");
            start.elapsed()
        };
        let flag = CancelFlag::new();
        let cx = Context::default().with_cancel(flag.clone());
        let delay = full / 10;
        let canceller = thread::spawn(move || {
            thread::sleep(delay);
            flag.cancel();
        });
        let start = Instant::now();
        let result = run(&cx);
        let stopped = start.elapsed();
        canceller.join().unwrap();
        println!("full run {full:?}; cancelled after {delay:?}, stopped after {stopped:?}");
        assert_eq!(result.unwrap_err(), BuildError::Cancelled);
        if stopped.as_secs_f64() < full.as_secs_f64() * 0.6 {
            return;
        }
        tries.push((full, stopped));
    }
    panic!("never stopped well before the full run (full, stopped): {tries:?}");
}

#[test]
fn cancelling_stops_a_long_chain_midway() {
    // Counted in steps, not time: the chain waits at its fifth union until another thread has
    // cancelled, then must stop at the next checkpoint, with 35 unions left undone.
    let solids = spheres(40);
    let flag = CancelFlag::new();
    let cx = Context::default().with_cancel(flag.clone());
    let reached = Arc::new(AtomicUsize::new(0));
    let seen = reached.clone();
    let canceller = thread::spawn(move || {
        while seen.load(Ordering::Acquire) < 5 {
            thread::yield_now();
        }
        flag.cancel();
    });
    let mut joined = Solid::empty();
    let mut result = Ok(());
    for s in &solids {
        if let Err(e) = cx.checkpoint() {
            result = Err(e);
            break;
        }
        joined = joined.union(s);
        let done = reached.fetch_add(1, Ordering::AcqRel) + 1;
        if done == 5 {
            while !cx.is_cancelled() {
                thread::yield_now();
            }
        }
    }
    canceller.join().unwrap();
    assert_eq!(result, Err(BuildError::Cancelled));
    assert_eq!(reached.load(Ordering::Acquire), 5);
    assert_eq!(joined.piece_count(), 1);
}

#[test]
fn cancelling_stops_a_long_batch_midway() {
    let solids = spheres(40);
    cancel_midway(|cx| Solid::union_all_checked(&solids, cx));
}
