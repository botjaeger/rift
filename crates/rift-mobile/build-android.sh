#!/usr/bin/env bash
# Build the phone core for Android (arm64 phones, x86_64 emulators) into the
# rift-term Expo module's jniLibs, which Gradle packages.
# Usage: crates/rift-mobile/build-android.sh [debug]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
flag=--release
if [ "${1:-}" = debug ]; then
  flag=
fi
out="$root/mobile-next/modules/rift-term/android/src/main/jniLibs"
cd "$root"
cargo ndk -t arm64-v8a -t x86_64 -P 26 -o "$out" build -p rift-mobile $flag
echo "built $out"
