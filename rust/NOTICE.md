# Third-party notices: the Rust library

ViewportKit's one native library (`viewportkit-ffi`, shipped as `ViewportKitFFI.xcframework`, VK-14) links the crates in both tables below. The readers (`viewportkit-formats-ffi`) link these crates, all under permissive licenses (checked against forge D-23). Regenerate with `cargo tree -p viewportkit-formats-ffi -e normal --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| adler2 v2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| anyhow v1.0.105 | MIT OR Apache-2.0 |
| base64 v0.22.1 | MIT OR Apache-2.0 |
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| bumpalo v3.20.4 | MIT OR Apache-2.0 |
| bytes v1.12.2 | MIT |
| camino v1.2.6 | MIT OR Apache-2.0 |
| cargo-platform v0.1.9 | MIT OR Apache-2.0 |
| cargo_metadata v0.19.2 | MIT |
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| crc32fast v1.5.6 | MIT OR Apache-2.0 |
| equivalent v1.0.3 | Apache-2.0 OR MIT |
| errno v0.3.15 | MIT OR Apache-2.0 |
| fastrand v2.5.0 | Apache-2.0 OR MIT |
| flate2 v1.1.11 | MIT OR Apache-2.0 |
| fs-err v2.11.0 | MIT/Apache-2.0 |
| getrandom v0.4.4 | MIT OR Apache-2.0 |
| hashbrown v0.17.2 | MIT OR Apache-2.0 |
| heck v0.5.0 | MIT OR Apache-2.0 |
| indexmap v2.14.2 | Apache-2.0 OR MIT |
| itoa v1.0.19 | MIT OR Apache-2.0 |
| libc v0.2.191 | MIT OR Apache-2.0 |
| log v0.4.35 | MIT OR Apache-2.0 |
| memchr v2.8.4 | Unlicense OR MIT |
| miniz_oxide v0.9.1 | MIT OR Zlib OR Apache-2.0 |
| once_cell v1.21.4 | MIT OR Apache-2.0 |
| proc-macro2 v1.0.107 | MIT OR Apache-2.0 |
| quick-xml v0.37.5 | MIT |
| quote v1.0.47 | MIT OR Apache-2.0 |
| rustix v1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| semver v1.0.28 | MIT OR Apache-2.0 |
| serde v1.0.230 | MIT OR Apache-2.0 |
| serde_core v1.0.230 | MIT OR Apache-2.0 |
| serde_derive v1.0.230 | MIT OR Apache-2.0 |
| serde_json v1.0.157 | MIT OR Apache-2.0 |
| simd-adler32 v0.3.10 | MIT |
| siphasher v0.3.11 | MIT/Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |
| syn v2.0.119 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| tempfile v3.27.0 | MIT OR Apache-2.0 |
| thiserror v2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl v2.0.21 | MIT OR Apache-2.0 |
| toml v0.5.11 | MIT/Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| uniffi v0.29.5 | MPL-2.0 |
| uniffi_core v0.29.5 | MPL-2.0 |
| uniffi_internal_macros v0.29.5 | MPL-2.0 |
| uniffi_macros v0.29.5 | MPL-2.0 |
| uniffi_meta v0.29.5 | MPL-2.0 |
| uniffi_pipeline v0.29.5 | MPL-2.0 |
| zip v2.6.1 | MIT |
| zmij v1.0.23 | MIT |
| zopfli v0.8.3 | Apache-2.0 |

## The renderer (spike)

`viewportkit-render` (in `ViewportKitFFI.xcframework`) links these crates for iOS, all permissive (checked against forge D-23; Unicode-3.0 only through a build-time proc-macro). Regenerate with `cargo tree -p viewportkit-render -e normal --prefix none --format '{p} {l}' --target aarch64-apple-ios`.

| Crate | License |
|---|---|
| arrayvec v0.7.9 | MIT OR Apache-2.0 |
| bit-set v0.8.0 | Apache-2.0 OR MIT |
| bit-vec v0.8.0 | Apache-2.0 OR MIT |
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| block v0.1.6 | MIT |
| bytemuck v1.25.2 | Zlib OR Apache-2.0 OR MIT |
| bytemuck_derive v1.12.1 | Zlib OR Apache-2.0 OR MIT |
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| codespan-reporting v0.12.0 | Apache-2.0 |
| core-foundation v0.10.1 | MIT OR Apache-2.0 |
| core-foundation-sys v0.8.7 | MIT OR Apache-2.0 |
| core-graphics-types v0.2.0 | MIT OR Apache-2.0 |
| document-features v0.2.12 | MIT OR Apache-2.0 |
| equivalent v1.0.3 | Apache-2.0 OR MIT |
| foldhash v0.1.5 | Zlib |
| foreign-types v0.5.0 | MIT/Apache-2.0 |
| foreign-types-macros v0.2.4 | MIT/Apache-2.0 |
| foreign-types-shared v0.3.1 | MIT/Apache-2.0 |
| glam v0.30.10 | MIT OR Apache-2.0 |
| half v2.7.1 | MIT OR Apache-2.0 |
| hashbrown v0.15.5 | MIT OR Apache-2.0 |
| hashbrown v0.17.2 | MIT OR Apache-2.0 |
| hexf-parse v0.2.1 | CC0-1.0 |
| indexmap v2.14.2 | Apache-2.0 OR MIT |
| libc v0.2.191 | MIT OR Apache-2.0 |
| libm v0.2.16 | MIT |
| litrs v1.1.0 | MIT OR Apache-2.0 |
| lock_api v0.4.14 | MIT OR Apache-2.0 |
| log v0.4.35 | MIT OR Apache-2.0 |
| malloc_buf v0.0.6 | MIT |
| metal v0.32.0 | MIT OR Apache-2.0 |
| naga v26.0.0 | MIT OR Apache-2.0 |
| num-traits v0.2.19 | MIT OR Apache-2.0 |
| objc v0.2.7 | MIT |
| once_cell v1.21.4 | MIT OR Apache-2.0 |
| parking_lot v0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core v0.9.12 | MIT OR Apache-2.0 |
| paste v1.0.15 | MIT OR Apache-2.0 |
| pollster v0.4.0 | Apache-2.0/MIT |
| proc-macro2 v1.0.107 | MIT OR Apache-2.0 |
| profiling v1.0.18 | MIT OR Apache-2.0 |
| quote v1.0.47 | MIT OR Apache-2.0 |
| raw-window-handle v0.6.2 | MIT OR Apache-2.0 OR Zlib |
| rustc-hash v1.1.0 | Apache-2.0/MIT |
| scopeguard v1.2.0 | MIT OR Apache-2.0 |
| serde_core v1.0.230 | MIT OR Apache-2.0 |
| smallvec v1.16.6 | MIT OR Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |
| syn v2.0.119 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| thiserror v2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl v2.0.21 | MIT OR Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-width v0.2.3 | MIT OR Apache-2.0 |
| wgpu v26.0.1 | MIT OR Apache-2.0 |
| wgpu-core v26.0.1 | MIT OR Apache-2.0 |
| wgpu-core-deps-apple v26.0.0 | MIT OR Apache-2.0 |
| wgpu-hal v26.0.6 | MIT OR Apache-2.0 |
| wgpu-types v26.0.0 | MIT OR Apache-2.0 |
| zerocopy v0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerocopy-derive v0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |

### The G-code layer

The G-code layer (`viewportkit-render`'s `layers::gcode`) adds no crates. It came from SlicerKit's `gpu/sk-gcode-render` (MPL-2.0, written from scratch). Its shaders port GCodeKitUI's own Metal shaders to WGSL. It contains no code from OrcaSlicer, PrusaSlicer, Bambu Studio or any other slicer. Tests only: `serde_json` (MIT OR Apache-2.0) reads the spec's vectors. Fuzzing only: `libfuzzer-sys` (MIT OR Apache-2.0, with LLVM's libFuzzer under Apache-2.0 WITH LLVM-exception).

## The geometry core

`viewportkit-mesh` and `viewportkit-generators` (the mesh type and the generator framework) link these crates, all permissive (checked against forge D-23; Unicode-3.0 and the proc-macro crates only at build time, through `viewportkit-generators-derive` and `serde_derive`). They add no crate the readers don't already list. Regenerate with `cargo tree -p viewportkit-generators -e normal,build --prefix none --format '{p} {l}'`.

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
| syn v2.0.119 | MIT OR Apache-2.0 |
| syn v3.0.10 | MIT OR Apache-2.0 |
| unicode-ident v1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| zmij v1.0.23 | MIT |

The generators' manifests are built by our own derive rather than schemars, which the plan named; schemars isn't a dependency.

### Geometry

`viewportkit-geometry` (solids and 2D shapes for the generators) adds Manifold in pure Rust, from our fork [`h3ckman/manifold-rust`](https://github.com/h3ckman/manifold-rust) pinned by commit (`8eb0202b0d3223aa89f170e5475b657335139ec9`, version 0.19.9), and the crates it brings, all permissive (checked against forge D-23; `rustversion` only at build time, as a proc-macro). It contains no C++ Manifold code: the fork's `cpp-reference` submodule is fetched with it but never built. The crates below are the ones the geometry core above doesn't already list. Regenerate with `cargo tree -p viewportkit-geometry -e normal --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| cfg-if v1.0.5 | MIT OR Apache-2.0 |
| clipper2-rust v2.0.4 | BSL-1.0 |
| dashu-base v0.5.1 | MIT OR Apache-2.0 |
| dashu-int v0.5.1 | MIT OR Apache-2.0 |
| dashu-ratio v0.5.1 | MIT OR Apache-2.0 |
| manifold-rust v0.19.9 (git, h3ckman fork) | Apache-2.0 |
| num-modular v0.6.5 | Apache-2.0 |
| num-traits v0.2.19 | MIT OR Apache-2.0 |
| rustc-hash v2.1.4 | Apache-2.0 OR MIT |
| rustversion v1.0.23 | MIT OR Apache-2.0 |
| static_assertions v1.1.0 | MIT OR Apache-2.0 |

### Text

`viewportkit-text` (fonts, shaping and glyph outlines for the generators) adds rustybuzz, the Rust port of HarfBuzz's shaping (MIT; not HarfBuzz's C library), ttf-parser, which rustybuzz re-exports and the crate draws outlines with, and RustCrypto's `sha2` for a font's SHA-256, with the crates they bring, all permissive (checked against forge D-23; `version_check` only at build time). The crates below are the ones the geometry core and geometry above don't already list. Regenerate with `cargo tree -p viewportkit-text -e normal,build --prefix none --format '{p} {l}'`.

| Crate | License |
|---|---|
| bitflags v2.13.2 | MIT OR Apache-2.0 |
| block-buffer v0.10.4 | MIT OR Apache-2.0 |
| bytemuck v1.25.2 | Zlib OR Apache-2.0 OR MIT |
| core_maths v0.1.1 | MIT |
| cpufeatures v0.2.17 | MIT OR Apache-2.0 |
| crypto-common v0.1.7 | MIT OR Apache-2.0 |
| digest v0.10.7 | MIT OR Apache-2.0 |
| generic-array v0.14.7 | MIT |
| libc v0.2.191 | MIT OR Apache-2.0 |
| libm v0.2.16 | MIT |
| log v0.4.35 | MIT OR Apache-2.0 |
| rustybuzz v0.20.1 | MIT |
| sha2 v0.10.9 | MIT OR Apache-2.0 |
| smallvec v1.16.6 | MIT OR Apache-2.0 |
| ttf-parser v0.25.1 | MIT OR Apache-2.0 |
| typenum v1.20.1 | MIT OR Apache-2.0 |
| unicode-bidi-mirroring v0.4.0 | MIT/Apache-2.0 |
| unicode-ccc v0.4.0 | MIT/Apache-2.0 |
| unicode-properties v0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-script v0.5.9 | MIT OR Apache-2.0 |
| version_check v0.9.5 | MIT/Apache-2.0 |

### Fonts

With its default `bundled-fonts` feature, `viewportkit-text` compiles in 19 font files from `third_party/fonts/`: 17 under the SIL Open Font License 1.1 and Roboto Slab and Yellowtail under Apache-2.0, each with its license file beside it. [`third_party/fonts/README.md`](../third_party/fonts/README.md) lists their sources, the subsetting, the Reserved Font Names and each file's SHA-256.
