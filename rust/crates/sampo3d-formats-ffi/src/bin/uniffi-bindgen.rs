// SPDX-License-Identifier: MPL-2.0
//! Generates the Swift (and later Kotlin) bindings: `scripts/build-ffi.sh` runs it on the one library (VK-14).
fn main() {
    uniffi::uniffi_bindgen_main()
}
