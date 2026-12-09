#!/usr/bin/env bash
# Builds the shared Rust code (apps/ios/bridge) for what Xcode is building:
# a device or the Simulator. Xcode links the library from
# build/rust/<platform>/libblackboxus.a.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
profile=mobile
flag="--profile mobile"
if [ "${CONFIGURATION:-Debug}" = "Debug" ]; then profile=debug; flag=; fi
case "${PLATFORM_NAME:-iphonesimulator}" in
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  iphoneos) target=aarch64-apple-ios ;;
  *) echo "error: unknown platform ${PLATFORM_NAME:-}"; exit 1 ;;
esac
# Xcode's own settings would confuse cargo's C compiler for other crates.
env -u SDKROOT -u IPHONEOS_DEPLOYMENT_TARGET -u MACOSX_DEPLOYMENT_TARGET \
  cargo build --locked $flag --target "$target" -p blackboxus-ios --manifest-path ../../Cargo.toml
out="build/rust/${PLATFORM_NAME:-iphonesimulator}"
mkdir -p "$out"
# The app and its AutoFill extension both run this; a copy then a rename
# means neither links a half-written library.
tmp="$(mktemp "$out/.libblackboxus.XXXXXX")"
cp "../../target/$target/$profile/libblackboxus.a" "$tmp"
mv -f "$tmp" "$out/libblackboxus.a"
