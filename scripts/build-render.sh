#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# Kept for SlicerKit's scripts/build-viewportkit-render.sh, which builds this repository at a
# pinned commit and takes the renderer's XCFramework from rust/build. The renderer ships in the
# one library (VK-14): this runs scripts/build-ffi.sh with the same arguments and copies
# Sampo3DFFI.xcframework to rust/build/Sampo3DRenderFFI.xcframework (its headers declare
# the Sampo3DRenderFFI module). Sampo3D's own Package.swift never reads the copy. Use
# scripts/build-ffi.sh here.
#
#   scripts/build-render.sh                     # iOS, iOS Simulator and macOS
#   scripts/build-render.sh --slice ios --slice ios-simulator   # repeatable
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
"$root/scripts/build-ffi.sh" "$@" >&2
out="$root/rust/build"
rm -rf "$out/Sampo3DRenderFFI.xcframework"
cp -R "$out/Sampo3DFFI.xcframework" "$out/Sampo3DRenderFFI.xcframework"
echo "$out/Sampo3DRenderFFI.xcframework"
