#!/usr/bin/env bash
# Build a release's artifacts and latest.json on your own machines: the same
# packages as .github/workflows/release.yml, without GitHub Actions minutes.
# Publish them with
#   scripts/publish-release.sh vX.Y.Z --dist target/release-local/vX.Y.Z
#
# Usage: scripts/release-local.sh vX.Y.Z [--only PART[,PART...] | --manifest]
#   --only      build only these parts: macos, linux, windows (default: every
#               part this machine can build)
#   --manifest  build nothing: write latest.json from the parts already there
#
# A Mac builds every part. Windows (Git Bash) and Linux build linux and
# windows in docker; macos needs a Mac (codesign, hdiutil), so build it there
# with `--only macos`, copy its target/release-local/vX.Y.Z/macos-arm64 folder
# into the same folder here and run this with --manifest. latest.json is
# written once all three parts are there.
#
# CARGO_BUILD_JOBS, when set, limits the docker builds too: every core
# compiling under emulation can run Docker's VM out of memory (the build then
# dies with exit 137).
#
# Builds a clean checkout of the tag (a temporary git worktree, so the
# working tree may hold anything): macOS for Apple silicon natively (Intel
# Macs are not supported after v0.35.0, their last release), Linux x86_64 and
# the Windows x86_64 zip (cross-built with mingw-w64) in docker
# (packaging/linux-verify.Dockerfile on linux/amd64, emulated on Apple
# silicon). Run scripts/gates.sh all on that commit first: this builds, it
# does not check.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=packaging/lib.sh
. packaging/lib.sh
# CHANGELOG.md is UTF-8; Windows' default codec is not
export PYTHONUTF8=1

USAGE="usage: scripts/release-local.sh vX.Y.Z [--only macos,linux,windows | --manifest]"
TAG=""
PARTS=""
MANIFEST_ONLY=0
while [ $# -gt 0 ]; do
    case "$1" in
        --only)     PARTS="${2:?--only needs macos, linux or windows}"; shift 2 ;;
        --manifest) MANIFEST_ONLY=1; shift ;;
        -h|--help)  rift_usage; exit 0 ;;
        v*)         TAG="$1"; shift ;;
        *)          rift_die "unknown argument: $1 ($USAGE)" ;;
    esac
done
[[ $TAG =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || rift_die "$USAGE"
[ "$MANIFEST_ONLY" = 0 ] || [ -z "$PARTS" ] || rift_die "--only and --manifest exclude each other"
HOST="$(uname -s)"
if [ "$MANIFEST_ONLY" = 0 ] && [ -z "$PARTS" ]; then
    if [ "$HOST" = Darwin ]; then PARTS=macos,linux,windows; else PARTS=linux,windows; fi
fi
for part in ${PARTS//,/ }; do
    case "$part" in
        macos) [ "$HOST" = Darwin ] || rift_die "the macos part needs a Mac (codesign, hdiutil)" ;;
        linux | windows)
            command -v docker >/dev/null || rift_die "docker is not installed (the $part part builds in it)"
            docker info >/dev/null 2>&1 || rift_die "docker is not running" ;;
        *) rift_die "unknown part: $part ($USAGE)" ;;
    esac
done
wants() { case ",$PARTS," in *",$1,"*) return 0 ;; *) return 1 ;; esac; }

VERSION="${TAG#v}"
git rev-parse -q --verify "refs/tags/$TAG" >/dev/null || rift_die "no tag $TAG"
[ "$(grep -m1 "^version = " <<<"$(git show "$TAG:Cargo.toml")")" = "version = \"$VERSION\"" ] ||
    rift_die "$TAG's Cargo.toml is not $VERSION"

DIST="$PWD/target/release-local/$TAG"
SRC="$PWD/target/release-local/src"
mkdir -p "$DIST"
# parts built earlier, here or on another machine, stay
rm -rf "$DIST/latest-json"
git worktree remove --force "$SRC" 2>/dev/null || rm -rf "$SRC"
git worktree add --detach "$SRC" "$TAG"
trap 'cd "$DIST" && git worktree remove --force "$SRC"' EXIT
# the tag's sources, this checkout's packaging (a packaging fix made after the
# tag still applies to it)
cp -R packaging/. "$SRC/packaging/"
cp scripts/release-manifest.py "$SRC/scripts/"
cd "$SRC"
unset CARGO_TARGET_DIR

if wants macos; then
    target=aarch64-apple-darwin arch=arm64
    rm -rf "$DIST/macos-$arch"
    rustup target add "$target" >/dev/null
    rm -f target/*.dmg target/*.tar.gz
    # one fixed identity: macOS keeps users' privacy grants across updates
    packaging/make-app.sh --target "$target" --sign "${RIFT_SIGN_IDENTITY:-Rift Signing}"
    packaging/make-dmg.sh --arch "$arch"
    packaging/make-tarball.sh --target "$target" --no-build
    mkdir -p "$DIST/macos-$arch"
    mv target/*.dmg target/*.tar.gz "$DIST/macos-$arch/"
    # the DMG's digest and its app's signature, for publish-release.sh on a
    # machine that cannot open a DMG
    rift_record_dmg target/Rift.app "$DIST/macos-$arch/Rift-$VERSION-$arch.dmg"
fi

IMAGE=rift-linux-verify-amd64
# docker's name for a folder here (Git Bash: C:/..., not /c/...)
host_path() { if command -v cygpath >/dev/null; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
# Run a build script in the image with the checkout at /src and the part's
# folder at /out. Cargo's output is in a docker volume: quicker than a shared
# folder, whose file modes dpkg-deb refuses on Windows; it must not be shared
# with the arm64 linux gate either.
in_docker() {
    local out="$1"
    rm -rf "$out"
    mkdir -p "$out"
    MSYS_NO_PATHCONV=1 docker run --rm --init --platform linux/amd64 \
        -v "$(host_path "$PWD"):/src" -w /src -v "$(host_path "$out"):/out" \
        -v rift-cargo-registry-amd64:/usr/local/cargo/registry \
        -v rift-release-target-amd64:/build \
        -e CARGO_TARGET_DIR=/build -e CARGO_BUILD_JOBS \
        "$IMAGE" bash -euc "$2"
}
if wants linux || wants windows; then
    docker build -q --platform linux/amd64 -t "$IMAGE" \
        -f packaging/linux-verify.Dockerfile packaging >/dev/null
fi
if wants linux; then
    in_docker "$DIST/linux-x86_64" '
        rm -f /build/*.deb /build/*.AppImage /build/*.tar.gz
        cargo build --release --locked
        packaging/make-deb.sh --no-build
        packaging/make-appimage.sh --no-build
        packaging/make-tarball.sh --no-build
        cp /build/*.deb /build/*.AppImage /build/*.tar.gz /out/'
fi
if wants windows; then
    # not signed (SmartScreen asks once); in latest.json like the others
    in_docker "$DIST/windows-x86_64" '
        rm -f /build/Rift-*-windows-*.zip
        packaging/make-windows-zip.sh
        cp /build/Rift-*-windows-*.zip /out/'
fi

MISSING=""
for d in macos-arm64 linux-x86_64 windows-x86_64; do
    [ -d "$DIST/$d" ] || MISSING="$MISSING $d"
done
if [ -n "$MISSING" ]; then
    [ "$MANIFEST_ONLY" = 0 ] || rift_die "missing under $DIST:$MISSING"
    echo "built $PARTS into $DIST; still missing:$MISSING"
    echo "next: build the rest with --only on another machine, copy it there, then scripts/release-local.sh $TAG --manifest"
    exit 0
fi
mkdir -p "$DIST/latest-json"
python3 scripts/release-manifest.py "$VERSION" "$DIST" -o "$DIST/latest-json/latest.json"
python3 scripts/release-manifest.py --verify "$DIST/latest-json/latest.json" "$DIST"
find "$DIST" -type f -print0 | xargs -0 ls -lh
echo "next: scripts/publish-release.sh $TAG --dist target/release-local/$TAG"
