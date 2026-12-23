#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# Writes the C headers from the crates' C ABIs with cbindgen (0.29.4): the renderer's,
# rust/crates/sampo3d-render/include/sampo3d_render.h, and photo to 3D's borrowed-memory calls,
# rust/crates/sampo3d-field-ffi/include/sampo3d_field.h. CI runs it and fails if a header in the
# repository differs.
#
#   cargo install cbindgen --version 0.29.4 --locked
#   scripts/render-header.sh
set -euo pipefail
crates="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/rust/crates"
crate="$crates/sampo3d-render"
cbindgen --quiet --config "$crate/cbindgen.toml" --crate sampo3d-render --output "$crate/include/sampo3d_render.h" "$crate"
crate="$crates/sampo3d-field-ffi"
cbindgen --quiet --config "$crate/cbindgen.toml" --crate sampo3d-field-ffi --output "$crate/include/sampo3d_field.h" "$crate"
