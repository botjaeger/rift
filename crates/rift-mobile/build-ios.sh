#!/usr/bin/env bash
# Build the phone core for iOS (device + simulator) as RiftMobile.xcframework
# inside the rift-term Expo module, which links it (RiftTerm.podspec), and
# copy its C header next to the module map Swift imports (RiftMobileCore/).
# Usage: crates/rift-mobile/build-ios.sh [debug]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
profile=release
flag=--release
if [ "${1:-}" = debug ]; then
  profile=debug
  flag=
fi
module="$root/mobile-next/modules/rift-term/ios"
out="$module/RiftMobile.xcframework"
cd "$root"
for t in aarch64-apple-ios aarch64-apple-ios-sim; do
  cargo build -p rift-mobile $flag --target "$t"
done
rm -rf "$out"
xcodebuild -create-xcframework \
  -library "target/aarch64-apple-ios/$profile/librift_mobile.a" \
  -library "target/aarch64-apple-ios-sim/$profile/librift_mobile.a" \
  -output "$out" >/dev/null
cp "$here/include/rift_mobile.h" "$module/RiftMobileCore/rift_mobile.h"
echo "built $out"
