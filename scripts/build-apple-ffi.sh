#!/usr/bin/env bash
# Builds cooee-ffi for Apple and lays out the `CooeeFFI` Swift package in apple/CooeeFFI:
#   CooeeFFIRust.xcframework   the static library for macOS (arm64 + x86_64), iOS device and iOS Simulator (arm64)
#   Sources/CooeeFFI/cooee_ffi.swift   UniFFI's Swift bindings, generated from the same build
# Both are generated (git-ignored); rerun this after any change to crates/cooee-ffi.
#
# Usage: scripts/build-apple-ffi.sh [--release] [--platforms macos,ios,ios-sim]
#   --release     optimized libraries (the default is debug, which is quicker for tests)
#   --platforms   only these slices (default: all three); `swift test` needs `macos`
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
pkg="$root/apple/CooeeFFI"
profile=debug
cargo_profile=()
platforms="macos,ios,ios-sim"

while (($#)); do
    case "$1" in
        --release) profile=release; cargo_profile=(--release) ;;
        --platforms) platforms="${2:?--platforms needs a list}"; shift ;;
        -h | --help) sed -n '2,9p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

targets_for() {
    case "$1" in
        macos) echo "aarch64-apple-darwin x86_64-apple-darwin" ;;
        ios) echo "aarch64-apple-ios" ;;
        ios-sim) echo "aarch64-apple-ios-sim" ;;
        *) echo "unknown platform: $1 (macos, ios, ios-sim)" >&2; exit 2 ;;
    esac
}

IFS=, read -r -a wanted <<<"$platforms"
for platform in "${wanted[@]}"; do
    for target in $(targets_for "$platform"); do
        if ! rustup target list --installed | grep -qx "$target"; then
            echo "missing Rust target $target: rustup target add $target" >&2
            exit 1
        fi
    done
done

# The OS floor `Package.swift` declares, for rustc and for the C the crates build (SQLite), so nothing links newer.
export MACOSX_DEPLOYMENT_TARGET=26.0 IPHONEOS_DEPLOYMENT_TARGET=26.0

cd "$root"
host="$(rustc -vV | sed -n 's/^host: //p')"
work="$root/target/apple-ffi/$profile"
rm -rf "$work"
mkdir -p "$work/headers"

# The library for every slice wanted, plus the host's for bindgen's library mode.
for platform in "${wanted[@]}"; do
    for target in $(targets_for "$platform"); do
        echo "==> cooee-ffi for $target ($profile)"
        cargo rustc -p cooee-ffi --lib --crate-type staticlib --target "$target" ${cargo_profile[@]+"${cargo_profile[@]}"}
    done
done
cargo rustc -p cooee-ffi --lib --crate-type cdylib ${cargo_profile[@]+"${cargo_profile[@]}"}

echo "==> Swift bindings"
cargo run -q -p cooee-ffi --features bindgen --bin uniffi-bindgen -- generate \
    --library "$root/target/$profile/libcooee_ffi.dylib" --language swift --out-dir "$work/gen"
cp "$work/gen/cooee_ffiFFI.h" "$work/headers/"
cp "$work/gen/cooee_ffiFFI.modulemap" "$work/headers/module.modulemap"

# One library per platform: macOS's two architectures joined.
libraries=()
for platform in "${wanted[@]}"; do
    read -r -a targets <<<"$(targets_for "$platform")"
    out="$work/$platform/libcooee_ffi.a"
    mkdir -p "$work/$platform"
    inputs=()
    for target in "${targets[@]}"; do inputs+=("$root/target/$target/$profile/libcooee_ffi.a"); done
    if ((${#inputs[@]} > 1)); then lipo -create "${inputs[@]}" -output "$out"; else cp "${inputs[0]}" "$out"; fi
    libraries+=(-library "$out" -headers "$work/headers")
done

echo "==> CooeeFFIRust.xcframework"
rm -rf "$pkg/CooeeFFIRust.xcframework"
xcodebuild -create-xcframework "${libraries[@]}" -output "$pkg/CooeeFFIRust.xcframework" >/dev/null
mkdir -p "$pkg/Sources/CooeeFFI"
cp "$work/gen/cooee_ffi.swift" "$pkg/Sources/CooeeFFI/cooee_ffi.swift"
echo "==> $pkg ready (host $host): cd apple/CooeeFFI && swift test"
