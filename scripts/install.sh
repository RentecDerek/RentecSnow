#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$here")
. "$here/common.sh"
cd "$root"
PATH="$HOME/.cargo/bin:$PATH"

MINIMUM_RUST=88

as_root() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    else
        command -v sudo >/dev/null 2>&1 || die "sudo is needed to run: $*"
        sudo "$@"
    fi
}

install_packages() {
    local kind=$1
    shift
    say "installing $* (this may ask for your password)"
    case "$kind" in
    apt) as_root apt-get update -qq && as_root apt-get install -y "$@" ;;
    pacman) as_root pacman -S --needed --noconfirm "$@" ;;
    esac
}

package_manager() {
    if command -v apt-get >/dev/null 2>&1; then
        echo apt
    elif command -v pacman >/dev/null 2>&1; then
        echo pacman
    else
        echo none
    fi
}

ensure_tools() {
    local windows=$1 manager wanted=()
    manager=$(package_manager)
    if ! command -v curl >/dev/null 2>&1 && ! command -v rustup >/dev/null 2>&1; then
        wanted+=(curl)
        [ "$manager" = apt ] && wanted+=(ca-certificates)
    fi
    if ! command -v cc >/dev/null 2>&1; then
        wanted+=(gcc)
        [ "$manager" = apt ] && wanted+=(libc6-dev)
    fi
    if $windows && ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
        case "$manager" in
        apt) wanted+=(gcc-mingw-w64-x86-64) ;;
        pacman) wanted+=(mingw-w64-gcc) ;;
        esac
    fi
    [ ${#wanted[@]} -eq 0 ] && return 0
    [ "$manager" != none ] || die "install a C compiler, curl and the mingw-w64 compiler, then run make install again"
    install_packages "$manager" "${wanted[@]}"
}

rust_minor() {
    "$@" rustc --version 2>/dev/null | sed -nE 's/^rustc 1\.([0-9]+).*/\1/p'
}

ensure_rustup() {
    command -v rustup >/dev/null 2>&1 && return 0
    say "installing Rust into ~/.cargo and ~/.rustup"
    if ! curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
        RUSTUP_INIT_SKIP_PATH_CHECK=yes sh -s -- -y --profile minimal >/dev/null; then
        die "Rust did not install, see https://rustup.rs"
    fi
    command -v rustup >/dev/null 2>&1 || die "Rust did not install, see https://rustup.rs"
}

ensure_stable() {
    local minor
    minor=$(rust_minor rustup run stable)
    if [ -z "$minor" ] || [ "$minor" -lt "$MINIMUM_RUST" ]; then
        say "updating Rust"
        rustup toolchain install stable --profile minimal >/dev/null
    fi
}

build_windows_from_linux() {
    ensure_tools true
    ensure_rustup
    ensure_stable
    rustup target add --toolchain stable "$WINDOWS_TARGET" >/dev/null 2>&1 ||
        die "could not add the Windows target to Rust"
    say "building, the first time takes a few minutes"
    rustup run stable cargo build --release --locked --target "$WINDOWS_TARGET"
    BUILT="target/$WINDOWS_TARGET/release/rentecsnow.exe"
}

build_native() {
    if ! command -v cargo >/dev/null 2>&1; then
        [ "$PLATFORM" = linux ] || die "Rust is needed, install it from https://rustup.rs and run make install again"
        ensure_tools false
        ensure_rustup
    fi
    if command -v rustup >/dev/null 2>&1; then
        ensure_stable
        say "building, the first time takes a few minutes"
        rustup run stable cargo build --release --locked
    else
        local minor
        minor=$(rust_minor)
        [ -n "$minor" ] && [ "$minor" -ge "$MINIMUM_RUST" ] || die "Rust 1.$MINIMUM_RUST or newer is needed"
        say "building, the first time takes a few minutes"
        cargo build --release --locked
    fi
    BUILT="target/release/$(program_name)"
}

build() {
    case "$PLATFORM" in
    wsl) build_windows_from_linux ;;
    windows | linux) build_native ;;
    *) die "this system is not supported, RentecSnow runs on Windows and on Hyprland" ;;
    esac
    [ -f "$BUILT" ] || die "the build did not produce $BUILT"
}

install_windows() {
    local folder program restart=false tries
    folder=$(install_dir)
    program="$folder/rentecsnow.exe"
    mkdir -p "$folder"
    if is_running; then
        restart=true
        stop_program "$program" || die "could not stop the running RentecSnow, quit it from its tray icon and run make install again"
    fi
    for tries in 1 2 3 4 5; do
        cp -f "$BUILT" "$program" 2>/dev/null && break
        sleep 0.5
    done
    cmp -s "$BUILT" "$program" || die "could not copy the program to $folder"
    say "installed $program"
    if $restart; then
        start_program "$program"
        say "restarted"
    else
        say "run ./RentecSnow to start it"
    fi
}

install_linux() {
    local folder
    folder=$(install_dir)
    install -Dm755 "$BUILT" "$folder/rentecsnow"
    say "installed $folder/rentecsnow"
    say "run ./RentecSnow to start it"
}

uninstall() {
    local folder program
    folder=$(install_dir)
    program="$folder/$(program_name)"
    stop_program "$program" || true
    case "$PLATFORM" in
    wsl | windows)
        if [ -f "$program" ]; then
            run_program "$program" --start-with-windows off || true
        fi
        rm -f "$program"
        rmdir "$folder" 2>/dev/null || true
        ;;
    linux) rm -f "$program" ;;
    esac
    say "removed $program"

    local link="$HOME/.local/bin/RentecSnow" managed="${XDG_DATA_HOME:-$HOME/.local/share}/rentecsnow"
    if [ -L "$link" ] && [ "$(readlink -f "$link")" = "$root/RentecSnow" ]; then
        rm -f "$link"
    fi
    if [ "$root" = "$managed/source" ]; then
        cd /
        rm -rf "$managed"
        say "removed $managed"
    fi
}

case "${1:-install}" in
build)
    build
    say "built $BUILT"
    ;;
uninstall)
    case "$PLATFORM" in
    wsl) wsl_setup ;;
    windows) windows_setup ;;
    esac
    uninstall
    ;;
install)
    case "$PLATFORM" in
    wsl)
        wsl_setup
        build
        install_windows
        ;;
    windows)
        windows_setup
        build
        install_windows
        ;;
    *)
        build
        install_linux
        ;;
    esac
    ;;
*)
    die "use: make install, make build or make uninstall"
    ;;
esac
