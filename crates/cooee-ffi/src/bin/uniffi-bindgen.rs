//! `UniFFI`'s bindgen, pinned to this crate's `uniffi`: `scripts/build-apple-ffi.sh` runs it in library mode.

fn main() {
    uniffi::uniffi_bindgen_main();
}
