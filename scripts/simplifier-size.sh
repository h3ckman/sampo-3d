#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# The simplifier trial's binary-size measure (h3ckman/sampo-3d#79): builds three tiny libraries
# for the iOS device (sampo3d-bench's examples size_baseline, size_decimate and size_meshopt) in
# release with the workspace's profile, strips them as an app's build does (strip -x), and
# prints their sizes and the differences: what decimate.rs costs, what meshoptimizer-rs costs,
# and what swapping one for the other would change.
#
#   scripts/simplifier-size.sh
#
# Needs Xcode and rustup's aarch64-apple-ios target.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
target=aarch64-apple-ios
out="$root/rust/target/size"
export IPHONEOS_DEPLOYMENT_TARGET=17.0

size_of() {
  local name=$1
  cargo build --manifest-path "$root/rust/Cargo.toml" --release --locked -q -p sampo3d-bench \
    --example "size_$name" --target "$target" --target-dir "$out" >&2
  local stripped="$out/size_$name.stripped.dylib"
  cp "$out/$target/release/examples/libsize_$name.dylib" "$stripped"
  xcrun strip -x "$stripped"
  stat -f %z "$stripped"
}

baseline=$(size_of baseline)
decimate=$(size_of decimate)
meshopt=$(size_of meshopt)
echo "size_baseline: $baseline bytes stripped"
echo "size_decimate: $decimate bytes stripped"
echo "size_meshopt: $meshopt bytes stripped"
echo "decimate.rs over the baseline: $(( decimate - baseline )) bytes"
echo "meshoptimizer-rs over the baseline: $(( meshopt - baseline )) bytes"
echo "swapping decimate.rs for meshoptimizer-rs: $(( meshopt - decimate )) bytes"
