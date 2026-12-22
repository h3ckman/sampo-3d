#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# Writes rust/crates/sampo3d-render/include/sampo3d_render.h from the crate's C ABI
# with cbindgen (0.29.4). CI runs it and fails if the header in the repository differs.
#
#   cargo install cbindgen --version 0.29.4 --locked
#   scripts/render-header.sh
set -euo pipefail
crate="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/rust/crates/sampo3d-render"
cbindgen --quiet --config "$crate/cbindgen.toml" --crate sampo3d-render --output "$crate/include/sampo3d_render.h" "$crate"
