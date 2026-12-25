# Third-party notices: the Rust library

**The license texts** of everything the library ships, these crates, the bundled fonts and Rust's standard library, are in the Swift package's `Sampo3DLicenses` product, for an app to show offline: [`notices.json`](../Sources/Sampo3DLicenses/Resources/notices.json), one notice for each `shipped` row of [`third-party.json`](../third-party.json), which says where each text was read. After a dependency, font or toolchain change, bring the rows up to date, then run `scripts/license-texts.py --write`; CI fails while the texts are out of date.

Sampo3D's one native library (`sampo3d-ffi`, shipped as `Sampo3DFFI.xcframework`, VK-14) links the crates in both tables below. The readers (`sampo3d-formats-ffi`) link these crates, all under permissive licenses (checked against forge D-23). Regenerate with `cargo tree -p sampo3d-formats-ffi -e normal --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| anyhow v1.0.105 | MIT OR Apache-2.0 |
| async-trait v0.1.92 | MIT OR Apache-2.0 |
| base64 v0.23.1 | MIT OR Apache-2.0 |
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| bumpalo v3.20.4 | MIT OR Apache-2.0 |
| bytes v1.12.2 | MIT |
| camino v1.2.6 | MIT OR Apache-2.0 |
| cargo-platform v0.3.3 | MIT OR Apache-2.0 |
| cargo_metadata v0.23.1 | MIT |
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| constant_time_eq v0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| crc32fast v1.5.6 | MIT OR Apache-2.0 |
| equivalent v1.0.3 | Apache-2.0 OR MIT |
| errno v0.3.15 | MIT OR Apache-2.0 |
| fastrand v2.5.0 | Apache-2.0 OR MIT |
| flate2 v1.1.11 | MIT OR Apache-2.0 |
| fs-err v3.3.2 | MIT OR Apache-2.0 |
| getrandom v0.4.4 | MIT OR Apache-2.0 |
| hashbrown v0.17.2 | MIT OR Apache-2.0 |
| heck v0.5.0 | MIT OR Apache-2.0 |
| indexmap v2.15.0 | Apache-2.0 OR MIT |
| itoa v1.0.19 | MIT OR Apache-2.0 |
| libc v0.2.192 | MIT OR Apache-2.0 |
| log v0.4.35 | MIT OR Apache-2.0 |
| memchr v2.8.4 | Unlicense OR MIT |
| nix v0.32.0 | MIT |
| once_cell v1.21.4 | MIT OR Apache-2.0 |
| proc-macro2 v1.0.107 | MIT OR Apache-2.0 |
| quick-xml v0.42.0 | MIT |
| quote v1.0.47 | MIT OR Apache-2.0 |
| rustix v1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| semver v1.0.28 | MIT OR Apache-2.0 |
| serde v1.0.230 | MIT OR Apache-2.0 |
| serde_core v1.0.230 | MIT OR Apache-2.0 |
| serde_derive v1.0.230 | MIT OR Apache-2.0 |
| serde_json v1.0.157 | MIT OR Apache-2.0 |
| serde_spanned v1.1.3 | MIT OR Apache-2.0 |
| simd-adler32 v0.3.10 | MIT |
| siphasher v1.0.5 | MIT OR Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |
| syn v2.0.119 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| tempfile v3.27.0 | MIT OR Apache-2.0 |
| thiserror v2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl v2.0.21 | MIT OR Apache-2.0 |
| toml v1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_datetime v1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser v1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_writer v1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| typed-path v0.13.0 | MIT OR Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| uniffi v0.33.0 | MPL-2.0 |
| uniffi_core v0.33.0 | MPL-2.0 |
| uniffi_internal_macros v0.33.0 | MPL-2.0 |
| uniffi_macros v0.33.0 | MPL-2.0 |
| uniffi_meta v0.33.0 | MPL-2.0 |
| uniffi_pipeline v0.33.0 | MPL-2.0 |
| winnow v1.0.5 | MIT |
| zeroize v1.9.2 | Apache-2.0 OR MIT |
| zeroize_derive v1.5.0 | Apache-2.0 OR MIT |
| zip v9.10.0 | MIT |
| zlib-rs v0.6.10 | Zlib |
| zmij v1.0.23 | MIT |
| zopfli v0.8.4 | Apache-2.0 |

## The renderer (spike)

`sampo3d-render` (in `Sampo3DFFI.xcframework`) links these crates for iOS, all permissive (checked against forge D-23; Unicode-3.0 only through a build-time proc-macro). Regenerate with `cargo tree -p sampo3d-render -e normal --prefix none --format '{p} {l}' --target aarch64-apple-ios`. The wgpu crates (wgpu, wgpu-core, wgpu-core-deps-apple, wgpu-hal, wgpu-types, naga, naga-types, wgpu-naga-bridge, wgpu-sync) come from git: Alex's fork, [`h3ckman/wgpu`](https://github.com/h3ckman/wgpu), at `1034dae36cd84ace574327c3da559e487ffcc6e7` (tag `thingforge-31.0.1-memory.1`), with the same versions and licenses as below. That's [`gfx-rs/wgpu`](https://github.com/gfx-rs/wgpu) at `5df0d2db9d8cafa49d46e2c3e42b6b450fbb646d` (the v31.0.1 tag plus one fix for the iOS Simulator, [#52](https://github.com/h3ckman/sampo-3d/issues/52)) plus three Metal commits: memory budget thresholds and memory counters ([#78](https://github.com/h3ckman/sampo-3d/issues/78)).

| Crate | License |
|---|---|
| arrayvec v0.7.9 | MIT OR Apache-2.0 |
| bit-set v0.11.1 | Apache-2.0 OR MIT |
| bit-vec v0.10.2 | Apache-2.0 OR MIT |
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| block2 v0.6.2 | MIT |
| bytemuck v1.25.2 | Zlib OR Apache-2.0 OR MIT |
| bytemuck_derive v1.12.1 | Zlib OR Apache-2.0 OR MIT |
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| codespan-reporting v0.13.1 | Apache-2.0 |
| concurrent-queue v2.5.0 | Apache-2.0 OR MIT |
| crossbeam-utils v0.8.23 | MIT OR Apache-2.0 |
| document-features v0.2.12 | MIT OR Apache-2.0 |
| equivalent v1.0.3 | Apache-2.0 OR MIT |
| foldhash v0.2.0 | Zlib |
| glam v0.34.3 | MIT OR Apache-2.0 |
| half v2.7.1 | MIT OR Apache-2.0 |
| hashbrown v0.17.2 | MIT OR Apache-2.0 |
| indexmap v2.15.0 | Apache-2.0 OR MIT |
| libc v0.2.192 | MIT OR Apache-2.0 |
| libloading v0.8.9 | ISC |
| libm v0.2.16 | MIT |
| litrs v1.1.0 | MIT OR Apache-2.0 |
| lock_api v0.4.14 | MIT OR Apache-2.0 |
| log v0.4.35 | MIT OR Apache-2.0 |
| macro_rules_attribute v0.2.3 | Apache-2.0 OR MIT OR Zlib |
| macro_rules_attribute-proc_macro v0.2.3 | Apache-2.0 OR MIT OR Zlib |
| naga v31.0.1 | MIT OR Apache-2.0 |
| naga-types v31.0.1 | MIT OR Apache-2.0 |
| num-traits v0.2.19 | MIT OR Apache-2.0 |
| objc2 v0.6.5 | MIT |
| objc2-core-foundation v0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-core-graphics v0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-encode v4.1.0 | MIT |
| objc2-foundation v0.3.2 | MIT |
| objc2-metal v0.3.2 | Zlib OR Apache-2.0 OR MIT |
| objc2-quartz-core v0.3.2 | Zlib OR Apache-2.0 OR MIT |
| once_cell v1.21.4 | MIT OR Apache-2.0 |
| parking_lot v0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core v0.9.12 | MIT OR Apache-2.0 |
| pastey v0.2.3 | MIT OR Apache-2.0 |
| pollster v1.0.3 | MIT OR Apache-2.0 |
| proc-macro2 v1.0.107 | MIT OR Apache-2.0 |
| profiling v1.0.18 | MIT OR Apache-2.0 |
| quote v1.0.47 | MIT OR Apache-2.0 |
| raw-window-handle v0.6.2 | MIT OR Apache-2.0 OR Zlib |
| raw-window-metal v1.1.0 | MIT OR Apache-2.0 |
| rustc-hash v1.1.0 | Apache-2.0/MIT |
| scopeguard v1.2.0 | MIT OR Apache-2.0 |
| smallvec v1.16.7 | MIT OR Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |
| syn v2.0.119 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| thiserror v2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl v2.0.21 | MIT OR Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-width v0.2.3 | MIT OR Apache-2.0 |
| wgpu v31.0.1 | MIT OR Apache-2.0 |
| wgpu-core v31.0.1 | MIT OR Apache-2.0 |
| wgpu-core-deps-apple v31.0.1 | MIT OR Apache-2.0 |
| wgpu-hal v31.0.1 | MIT OR Apache-2.0 |
| wgpu-naga-bridge v31.0.1 | MIT OR Apache-2.0 |
| wgpu-sync v31.0.1 | MIT OR Apache-2.0 |
| wgpu-types v31.0.1 | MIT OR Apache-2.0 |
| zerocopy v0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerocopy-derive v0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |

### The G-code layer

The G-code layer (`sampo3d-render`'s `layers::gcode`) adds no crates. It came from SlicerKit's `gpu/sk-gcode-render` (MPL-2.0, written from scratch). Its shaders port GCodeKitUI's own Metal shaders to WGSL. It contains no code from OrcaSlicer, PrusaSlicer, Bambu Studio or any other slicer. Tests only: `serde_json` (MIT OR Apache-2.0) reads the spec's vectors. Fuzzing only: `libfuzzer-sys` (MIT OR Apache-2.0, with LLVM's libFuzzer under Apache-2.0 WITH LLVM-exception).

## Photo to 3D

`sampo3d-field` and `sampo3d-field-ffi` (a triplane or grid to a printable mesh) add no crates: their dependencies (`serde`, `serde_json`, `wgpu`, `pollster`, `bytemuck`, `uniffi`, and on Apple platforms `objc2` and `objc2-metal` for the host's Metal buffers, [#94](https://github.com/h3ckman/sampo-3d/issues/94)) are listed above and below, and `sampo3d-field-ffi` links the renderer (`sampo3d-render`) for its GPU context. Check with `cargo tree -p sampo3d-field-ffi -e normal,build --prefix none --format '{p} {l}' --target aarch64-apple-ios`. Tests only: `jsonschema` (MIT) checks `spec/formats`' examples against their schemas, and `naga` validates the decoder's shader. The decoder follows TripoSR's code (MIT, Stability AI and Tripo AI): its arithmetic is reimplemented, not copied. The marching-cubes case table is built from our own rule, not copied from any table.

## Benchmarks (never shipped)

`sampo3d-bench` holds measurements only (the simplifier trial and the 3D text benchmark); no product crate depends on it. It adds `meshoptimizer-rs` 0.2.20 (MIT, the pure-Rust meshoptimizer port the simplifier trial measures) and `libc` (MIT OR Apache-2.0, for peak memory). It also uses crates listed above. Both licenses are checked against forge D-23.

## The geometry core

`sampo3d-mesh` and `sampo3d-generators` (the mesh type and the generator framework) link these crates, all permissive (checked against forge D-23; Unicode-3.0 and the proc-macro crates only at build time, through `sampo3d-generators-derive` and `serde_derive`). They add no crate the readers don't already list. Regenerate with `cargo tree -p sampo3d-generators -e normal,build --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| itoa v1.0.19 | MIT OR Apache-2.0 |
| memchr v2.8.4 | Unlicense OR MIT |
| proc-macro2 v1.0.107 | MIT OR Apache-2.0 |
| quote v1.0.47 | MIT OR Apache-2.0 |
| serde v1.0.230 | MIT OR Apache-2.0 |
| serde_core v1.0.230 | MIT OR Apache-2.0 |
| serde_derive v1.0.230 | MIT OR Apache-2.0 |
| serde_json v1.0.157 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zmij v1.0.23 | MIT |

The generators' manifests are built by our own derive rather than schemars, which the plan named; schemars isn't a dependency.

### Geometry

`sampo3d-geometry` (solids and 2D shapes for the generators) adds Manifold in pure Rust, from our fork [`h3ckman/manifold-rust`](https://github.com/h3ckman/manifold-rust) pinned by commit (`6cf9935d1a4435962e8c8f485aa55173b7c26319`, version 0.19.9), and the crates it brings, all permissive (checked against forge D-23; `rustversion` only at build time, as a proc-macro). It contains no C++ Manifold code: the fork's `cpp-reference` submodule is fetched with it but never built. On native targets it turns on the fork's `parallel` feature, which brings rayon, rayon-core, crossbeam-deque, crossbeam-epoch and either (each MIT OR Apache-2.0, as their own `LICENSE-MIT` and `LICENSE-APACHE` files say; crossbeam-utils, which they also use, is in the renderer's table); WebAssembly builds leave them out ([#91](https://github.com/h3ckman/sampo-3d/issues/91)). The crates below are the ones the geometry core above doesn't already list. Regenerate with `cargo tree -p sampo3d-geometry -e normal --prefix none --format '{p} {l}' --target aarch64-apple-ios`.

| Crate | License |
|---|---|
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| clipper2-rust v2.0.4 | BSL-1.0 |
| crossbeam-deque v0.8.8 | MIT OR Apache-2.0 |
| crossbeam-epoch v0.9.21 | MIT OR Apache-2.0 |
| dashu-base v0.5.1 | MIT OR Apache-2.0 |
| dashu-int v0.5.1 | MIT OR Apache-2.0 |
| dashu-ratio v0.5.1 | MIT OR Apache-2.0 |
| either v1.19.0 | MIT OR Apache-2.0 |
| manifold-rust v0.19.9 (git, h3ckman fork) | Apache-2.0 |
| num-modular v0.6.5 | Apache-2.0 |
| num-traits v0.2.19 | MIT OR Apache-2.0 |
| rayon v1.12.0 | MIT OR Apache-2.0 |
| rayon-core v1.13.0 | MIT OR Apache-2.0 |
| rustc-hash v2.1.5 | Apache-2.0 OR MIT |
| rustversion v1.0.23 | MIT OR Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |

### Text

`sampo3d-text` (fonts, shaping and glyph outlines for the generators) adds rustybuzz, the Rust port of HarfBuzz's shaping (MIT; not HarfBuzz's C library), ttf-parser, which rustybuzz re-exports and the crate draws outlines with, and RustCrypto's `sha2` for a font's SHA-256, with the crates they bring, all permissive (checked against forge D-23; `version_check` only at build time). The crates below are the ones the geometry core and geometry above don't already list. Regenerate with `cargo tree -p sampo3d-text -e normal,build --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| autocfg v1.5.2 | Apache-2.0 OR MIT |
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| block-buffer v0.12.3 | MIT OR Apache-2.0 |
| bytemuck v1.25.2 | Zlib OR Apache-2.0 OR MIT |
| core_maths v0.1.1 | MIT |
| cpufeatures v0.3.2 | MIT OR Apache-2.0 |
| crypto-common v0.2.2 | MIT OR Apache-2.0 |
| digest v0.11.3 | MIT OR Apache-2.0 |
| hybrid-array v0.4.16 | MIT OR Apache-2.0 |
| libc v0.2.192 | MIT OR Apache-2.0 |
| libm v0.2.16 | MIT |
| log v0.4.35 | MIT OR Apache-2.0 |
| rustybuzz v0.20.1 | MIT |
| sha2 v0.11.3 | MIT OR Apache-2.0 |
| smallvec v1.16.7 | MIT OR Apache-2.0 |
| ttf-parser v0.25.1 | MIT OR Apache-2.0 |
| typenum v1.20.1 | MIT OR Apache-2.0 |
| unicode-bidi-mirroring v0.4.0 | MIT/Apache-2.0 |
| unicode-ccc v0.4.0 | MIT/Apache-2.0 |
| unicode-properties v0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-script v0.5.9 | MIT OR Apache-2.0 |

### Fonts

With its default `bundled-fonts` feature, `sampo3d-text` compiles in 19 font files from `third_party/fonts/`: 17 under the SIL Open Font License 1.1 and Roboto Slab and Yellowtail under Apache-2.0, each with its license file beside it. [`third_party/fonts/README.md`](../third_party/fonts/README.md) lists their sources, the subsetting, the Reserved Font Names and each file's SHA-256.
