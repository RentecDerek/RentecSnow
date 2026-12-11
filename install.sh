#!/usr/bin/env bash
set -euo pipefail

REPO=${RENTECSNOW_REPO:-RentecDerek/RentecSnow}
BRANCH=${RENTECSNOW_BRANCH:-main}
KEEP=${RENTECSNOW_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/rentecsnow}

say() {
    printf 'RentecSnow: %s\n' "$*"
}

die() {
    printf 'RentecSnow: %s\n' "$*" >&2
    exit 1
}

main() {
    command -v curl >/dev/null 2>&1 || die "curl is needed"
    command -v tar >/dev/null 2>&1 || die "tar is needed"

    local fresh source="$KEEP/source"
    mkdir -p "$KEEP"
    fresh=$(mktemp -d "$KEEP/download.XXXXXX")
    trap 'rm -rf "$fresh"' EXIT

    say "downloading from github.com/$REPO"
    curl -fsSL "https://github.com/$REPO/archive/refs/heads/$BRANCH.tar.gz" |
        tar -xz -C "$fresh" --strip-components=1 || die "the download failed"
    [ -f "$fresh/scripts/install.sh" ] || die "the download is incomplete"

    if [ -d "$source/target" ]; then
        mv "$source/target" "$fresh/target"
    fi
    rm -rf "$source"
    mv "$fresh" "$source"
    trap - EXIT

    bash "$source/scripts/install.sh" install

    . "$source/scripts/common.sh"
    local launcher="$source/RentecSnow"
    case "$PLATFORM" in
    wsl | linux)
        mkdir -p "$HOME/.local/bin"
        ln -sf "$source/RentecSnow" "$HOME/.local/bin/RentecSnow"
        launcher="$HOME/.local/bin/RentecSnow"
        case ":$PATH:" in
        *":$HOME/.local/bin:"*) launcher=RentecSnow ;;
        esac
        ;;
    esac

    bash "$source/RentecSnow" start
    say "to control it: $launcher stop, $launcher status, $launcher autostart on"
    say "to update it, run the install command again. To remove it: $launcher uninstall"
}

main "$@"
