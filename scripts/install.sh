#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$here")
. "$here/common.sh"
cd "$root"
PATH="$HOME/.cargo/bin:$PATH"

can_build() {
    command -v cargo >/dev/null 2>&1 || return 1
    [ -z "${1:-}" ] && return 0
    [ -d "$(rustc --print sysroot 2>/dev/null)/lib/rustlib/$1" ] || return 1
    command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1
}

repository() {
    local url
    url=$(git config --get remote.origin.url 2>/dev/null || true)
    case "$url" in
    *github.com[:/]*)
        url=${url#*github.com[:/]}
        echo "${url%.git}"
        ;;
    *) echo "$REPO_DEFAULT" ;;
    esac
}

prebuilt() {
    if [ -f dist/rentecsnow.exe ]; then
        echo dist/rentecsnow.exe
        return
    fi
    local url file=target/prebuilt/rentecsnow.exe
    url="https://github.com/$(repository)/releases/latest/download/rentecsnow.exe"
    mkdir -p target/prebuilt
    say "downloading $url" >&2
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$file" "$url" || rm -f "$file"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$file" "$url" || rm -f "$file"
    fi
    if [ ! -s "$file" ] || [ "$(head -c 2 "$file")" != MZ ]; then
        rm -f "$file"
        die "could not download the program. To build it instead, install Rust (https://rustup.rs), then run: rustup target add $WINDOWS_TARGET && sudo apt install mingw-w64 && make install"
    fi
    echo "$file"
}

install_windows() {
    local built=$1 folder program restart=false tries
    folder=$(install_dir)
    program="$folder/rentecsnow.exe"
    mkdir -p "$folder"
    if is_running; then
        restart=true
        stop_program "$program" || die "could not stop the running RentecSnow, quit it from its tray icon and run make install again"
    fi
    for tries in 1 2 3 4 5; do
        cp -f "$built" "$program" 2>/dev/null && break
        sleep 0.5
    done
    cmp -s "$built" "$program" || die "could not copy the program to $folder"
    say "installed $program"
    if $restart; then
        start_program "$program"
        say "restarted"
    else
        say "run ./RentecSnow to start it"
    fi
}

uninstall() {
    local folder program
    folder=$(install_dir)
    program="$folder/$(program_name)"
    stop_program "$program" || true
    case "$PLATFORM" in
    wsl | windows)
        [ -x "$program" ] && run_program "$program" --start-with-windows off || true
        rm -f "$program"
        rmdir "$folder" 2>/dev/null || true
        ;;
    linux) rm -f "$program" ;;
    esac
    say "removed $program"
}

if [ "${1:-}" = uninstall ]; then
    uninstall
    exit 0
fi

case "$PLATFORM" in
wsl)
    wsl_setup
    if [ -z "${RENTECSNOW_PREBUILT:-}" ] && can_build "$WINDOWS_TARGET"; then
        say "building from source"
        cargo build --release --locked --target "$WINDOWS_TARGET"
        install_windows "target/$WINDOWS_TARGET/release/rentecsnow.exe"
    else
        built=$(prebuilt)
        install_windows "$built"
    fi
    ;;
windows)
    windows_setup
    if [ -z "${RENTECSNOW_PREBUILT:-}" ] && can_build; then
        say "building from source"
        cargo build --release --locked
        install_windows target/release/rentecsnow.exe
    else
        built=$(prebuilt)
        install_windows "$built"
    fi
    ;;
linux)
    can_build || die "Rust is needed to build the Linux version, see https://rustup.rs"
    say "building from source"
    cargo build --release --locked
    install -Dm755 target/release/rentecsnow "$(install_dir)/rentecsnow"
    say "installed $(install_dir)/rentecsnow"
    say "run ./RentecSnow to start it"
    ;;
*)
    die "this system is not supported, RentecSnow runs on Windows and on Hyprland"
    ;;
esac
