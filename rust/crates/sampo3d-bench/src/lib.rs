// SPDX-License-Identifier: MPL-2.0
//! Measurements only, for questions 6 and 8 of forge's 3D memory plan
//! (<https://github.com/h3ckman/forge/blob/main/docs/plans/3d-memory.md>): the simplifier trial
//! (h3ckman/sampo-3d#79) and the 3D text benchmark (h3ckman/sampo-3d#80).
//!
//! Each benchmark runs its cases on fixed inputs, one case per child process so each peak
//! memory figure is that case's alone, and writes a run file in PerfKit's shape (`"schema": 1`;
//! forge decision D-54, and Part 2 of forge's PerfKit plan,
//! <https://github.com/h3ckman/forge/blob/main/docs/plans/perfkit.md>): an environment
//! fingerprint, then per benchmark its id, version, cold run, warm samples and their summary.
//!
//! Nothing here ships: no product crate depends on this one.

pub mod hausdorff;
pub mod meshes;
pub mod run;
pub mod stats;
