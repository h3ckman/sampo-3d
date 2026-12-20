#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# Builds the Rust XCFramework for a release (Sampo3DFFI, VK-14: iOS, iOS Simulator and
# macOS), zips it into rust/build/release/, writes SHA256SUMS, and points rust/ffi.lock.json at
# the release's download URL. The Release workflow runs it on a macOS runner, commits the lock file, and attaches the zip and
# SHA256SUMS to the release of that commit; run it locally to check a release build.
#
#   scripts/release-binaries.sh 0.3.0
set -euo pipefail
version="${1:?usage: scripts/release-binaries.sh <version>}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/rust/build/release"
base="https://github.com/h3ckman/sampo-3d/releases/download/$version"
name=Sampo3DFFI

"$root/scripts/build-ffi.sh"

rm -rf "$out" && mkdir -p "$out"
(cd "$root/rust/build" && ditto -c -k --sequesterRsrc --keepParent "$name.xcframework" "$out/$name.xcframework.zip")
(cd "$out" && shasum -a 256 ./*.zip | sed 's# \./# #' > SHA256SUMS)

# SwiftPM's binary-target checksum is the zip's SHA-256.
sum="$(awk -v f="$name.xcframework.zip" '$2 == f { print $1 }' "$out/SHA256SUMS")"
cat > "$root/rust/ffi.lock.json" <<JSON
{
  "about": "The published $name.xcframework that Package.swift uses when there is no local build (rust/build); written by scripts/release-binaries.sh.",
  "binary": {
    "version": "$version",
    "url": "$base/$name.xcframework.zip",
    "checksum": "$sum"
  }
}
JSON
cat "$out/SHA256SUMS"
