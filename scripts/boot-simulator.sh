#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
#
# Boots the one available simulator with this name on this iOS runtime, waits until it has
# finished booting, and prints its UDID on stdout (everything else goes to stderr).
#
#   scripts/boot-simulator.sh "iPhone 17" 27.2
#
# CI boots its simulators with this before xcodebuild test. On GitHub's xcode-27 image the UI
# test runner stalled before any test ran when xcodebuild booted the iPhone itself (#48).
set -euo pipefail

usage="usage: scripts/boot-simulator.sh <device name> <iOS version, such as 27.2>"
name="${1:?$usage}"
version="${2:?$usage}"
runtime="com.apple.CoreSimulator.SimRuntime.iOS-${version//./-}"

udids="$(xcrun simctl list devices available --json \
  | jq -r --arg runtime "$runtime" --arg name "$name" \
      '(.devices[$runtime] // [])[] | select(.name == $name) | .udid')"
count="$(grep -c . <<<"$udids" || true)"
if [ "$count" -ne 1 ]; then
  echo "error: expected one available \"$name\" on $runtime, found $count" >&2
  xcrun simctl list devices available >&2
  exit 1
fi

echo "Booting \"$name\" ($udids) on $runtime" >&2
xcrun simctl bootstatus "$udids" -b >&2
echo "$udids"
