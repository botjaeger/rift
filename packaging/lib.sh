#!/usr/bin/env bash
# Shared helpers for packaging/*.sh. Source AFTER cd-ing to the repo root.
# shellcheck shell=bash

# The version lives in exactly one place: [workspace.package] version.
rift_version() {
    awk -F'"' '
        /^\[workspace\.package\]/                     { sec = 1; next }
        /^\[/                                         { sec = 0 }
        sec && /^[[:space:]]*version[[:space:]]*=/    { print $2; exit }
    ' Cargo.toml
}

# Cargo writes into CARGO_TARGET_DIR when it is set (the docker verification
# points it at target/linux-docker so it cannot clobber the macOS target dir),
# so every artifact path has to be derived from the same value.
rift_default_target_dir() {
    printf '%s' "${CARGO_TARGET_DIR:-target}"
}

# The OS and architecture a build is FOR, from its --target triple (the host
# when empty): the Linux x86_64 release is built under emulation on Apple
# silicon, where `uname -m` names the host. Architectures follow the package
# names: arm64 on macOS (Apple silicon only), aarch64/x86_64 on Linux.
rift_target_os() {
    case "${1:-}" in
        *-apple-darwin) echo macos ;;
        *-linux-*)      echo linux ;;
        "") case "$(uname -s)" in
                Darwin) echo macos ;;
                Linux)  echo linux ;;
                *)      uname -s | tr '[:upper:]' '[:lower:]' ;;
            esac ;;
        *) rift_die "unsupported target triple: $1" ;;
    esac
}

rift_target_arch() {
    local triple="${1:-}" os arch
    os="$(rift_target_os "$triple")"
    if [ -n "$triple" ]; then arch="${triple%%-*}"; else arch="$(uname -m)"; fi
    case "$os:$arch" in
        macos:aarch64 | macos:arm64) echo arm64 ;;
        linux:arm64)                 echo aarch64 ;;
        *)                           echo "$arch" ;;
    esac
}

# Beside the DMG of a local release: its SHA-256 and its app's signature
# (read by scripts/publish-release.sh where no DMG can be opened).
RIFT_DMG_RECORD="dmg-signature.txt"

# Write that record for DMG, made from APP (macOS).
rift_record_dmg() {
    local app="$1" dmg="$2"
    {
        printf '%s  %s\n' "$(shasum -a 256 "$dmg" | cut -d' ' -f1)" "${dmg##*/}"
        codesign -d -r- "$app" 2>&1
    } >"$(dirname "$dmg")/$RIFT_DMG_RECORD"
}

# The calling script's header comment (everything after the shebang up to
# the first code line), without the comment markers: its --help text.
rift_usage() {
    awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
}

rift_die() {
    echo "error: $*" >&2
    exit 1
}
