#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
sdk=${1:-iphoneos}
arch=arm64
case "$sdk" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator)
        arch=$(uname -m)
        if [[ $arch == arm64 ]]; then target=aarch64-apple-ios-sim
        else target=x86_64-apple-ios
        fi ;;
    *) echo "Usage: bash mobile/ios/build.sh [iphoneos|iphonesimulator]" >&2; exit 2 ;;
esac
base="$PWD/build/m7-ios"
build="$base/$sdk"
mkdir -p "$build"
plutil -lint mobile/ios/Info.plist

# Check the native callback using synthetic AudioBufferLists on macOS.
cargo build --locked --release --target-dir "$base/cargo" -p anovahear-ffi
xcrun --sdk macosx clang++ -std=c++17 -O2 -Wall -Wextra -Iinclude -Isrc/m2 -Isrc/m7 \
    mobile/ios/CallbackTest.cpp src/m2/bridge.cpp src/m7/mobile.cpp \
    "$base/cargo/release/libanovahear_ffi.a" -framework AudioToolbox \
    -framework Security -framework CoreFoundation -liconv -lresolv -o "$build/CallbackTest"
"$build/CallbackTest"

rustup target add "$target"
IPHONEOS_DEPLOYMENT_TARGET=17.0 cargo build --locked --release --target "$target" \
    --target-dir "$base/cargo" -p anovahear-ffi
cmake -S mobile/ios -B "$build" -G Xcode -DCMAKE_SYSTEM_NAME=iOS \
    -DCMAKE_OSX_SYSROOT="$sdk" -DCMAKE_OSX_ARCHITECTURES="$arch" \
    -DCMAKE_OSX_DEPLOYMENT_TARGET=17.0 \
    -DANOVA_FFI="$base/cargo/$target/release/libanovahear_ffi.a"
cmake --build "$build" --config Release -- -sdk "$sdk" CODE_SIGNING_ALLOWED=NO \
    CONFIGURATION_BUILD_DIR="$build/Release-$sdk"
app="$build/Release-$sdk/AnovaHear.app"
plutil -lint "$app/Info.plist"
xcrun lipo "$app/AnovaHear" -verify_arch "$arch"
if [[ $sdk == iphonesimulator ]]; then
    codesign --force --sign - "$app"
fi
