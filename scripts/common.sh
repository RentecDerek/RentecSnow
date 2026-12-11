#!/usr/bin/env bash

REPO_DEFAULT=RentecDerek/RentecSnow
WINDOWS_TARGET=x86_64-pc-windows-gnu

say() {
    printf 'RentecSnow: %s\n' "$*"
}

die() {
    printf 'RentecSnow: %s\n' "$*" >&2
    exit 1
}

platform() {
    case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) echo windows ;;
    Linux)
        if grep -qi microsoft /proc/version 2>/dev/null; then
            echo wsl
        else
            echo linux
        fi
        ;;
    *) echo unknown ;;
    esac
}

PLATFORM=${RENTECSNOW_PLATFORM:-$(platform)}

wsl_setup() {
    [ -n "${WINDOWS_ROOT:-}" ] && return
    WINDOWS_ROOT=$(wslpath -u 'C:\Windows' 2>/dev/null) || die "cannot find the Windows drive from WSL"
    [ -x "$WINDOWS_ROOT/System32/cmd.exe" ] || die "cannot find Windows at $WINDOWS_ROOT"
    CMD="$WINDOWS_ROOT/System32/cmd.exe"
    TASKLIST="$WINDOWS_ROOT/System32/tasklist.exe"
    TASKKILL="$WINDOWS_ROOT/System32/taskkill.exe"
    POWERSHELL="$WINDOWS_ROOT/System32/WindowsPowerShell/v1.0/powershell.exe"
    if [ -z "${WSL_INTEROP:-}" ]; then
        local socket
        for socket in /run/WSL/*_interop; do
            if [ -S "$socket" ] && (cd "$WINDOWS_ROOT" && WSL_INTEROP="$socket" "$CMD" /d /c ver >/dev/null 2>&1); then
                export WSL_INTEROP="$socket"
                break
            fi
        done
    fi
    (cd "$WINDOWS_ROOT" && "$CMD" /d /c ver >/dev/null 2>&1) || die "WSL cannot start Windows programs here (interop is off)"
}

windows_setup() {
    [ -n "${TASKLIST:-}" ] && return
    TASKLIST=tasklist
    TASKKILL=taskkill
    export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'
}

local_app_data() {
    case "$PLATFORM" in
    wsl)
        wsl_setup
        local folder
        folder=$(cd "$WINDOWS_ROOT" && "$CMD" /d /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')
        [ -n "$folder" ] || die "cannot read %LOCALAPPDATA% from Windows"
        wslpath -u "$folder"
        ;;
    windows)
        cygpath -u "$LOCALAPPDATA"
        ;;
    esac
}

install_dir() {
    case "$PLATFORM" in
    wsl | windows) echo "$(local_app_data)/Programs/RentecSnow" ;;
    linux) echo "${PREFIX:-$HOME/.local}/bin" ;;
    *) die "this system is not supported, RentecSnow runs on Windows and on Hyprland" ;;
    esac
}

program_name() {
    case "$PLATFORM" in
    wsl | windows) echo rentecsnow.exe ;;
    *) echo rentecsnow ;;
    esac
}

is_running() {
    local listing
    case "$PLATFORM" in
    wsl)
        wsl_setup
        listing=$(cd "$WINDOWS_ROOT" && "$TASKLIST" /FI "IMAGENAME eq rentecsnow.exe" /NH 2>/dev/null || true)
        ;;
    windows)
        windows_setup
        listing=$("$TASKLIST" /FI "IMAGENAME eq rentecsnow.exe" /NH 2>/dev/null || true)
        ;;
    linux)
        listing=$(pgrep -x rentecsnow 2>/dev/null | sed 's/.*/rentecsnow.exe/' || true)
        ;;
    esac
    [[ "${listing,,}" == *rentecsnow.exe* ]]
}

wait_until_stopped() {
    local tries
    for tries in 1 2 3 4 5 6 7 8 9 10; do
        is_running || return 0
        sleep 0.3
    done
    return 1
}

stop_program() {
    local program=$1
    is_running || return 0
    case "$PLATFORM" in
    wsl)
        [ -x "$program" ] && (cd "$WINDOWS_ROOT" && "$program" --quit >/dev/null 2>&1)
        wait_until_stopped && return 0
        (cd "$WINDOWS_ROOT" && "$TASKKILL" /IM rentecsnow.exe /F >/dev/null 2>&1)
        ;;
    windows)
        [ -x "$program" ] && "$program" --quit >/dev/null 2>&1
        wait_until_stopped && return 0
        "$TASKKILL" /IM rentecsnow.exe /F >/dev/null 2>&1
        ;;
    linux)
        pkill -x rentecsnow >/dev/null 2>&1
        ;;
    esac
    wait_until_stopped
}

powershell_quote() {
    printf "'%s'" "${1//\'/\'\'}"
}

start_program() {
    local program=$1
    shift
    case "$PLATFORM" in
    wsl)
        local command list="" argument
        command="Start-Process -FilePath $(powershell_quote "$(wslpath -w "$program")")"
        command+=" -WorkingDirectory $(powershell_quote "$(wslpath -w "$(dirname "$program")")")"
        for argument in "$@"; do
            case "$argument" in
            *[[:space:]]*) argument="\"$argument\"" ;;
            esac
            list+="${list:+,}$(powershell_quote "$argument")"
        done
        [ -n "$list" ] && command+=" -ArgumentList $list"
        (cd "$WINDOWS_ROOT" && "$POWERSHELL" -NoProfile -NonInteractive -EncodedCommand \
            "$(printf '%s' "$command" | iconv -f UTF-8 -t UTF-16LE | base64 -w0)" >/dev/null 2>&1)
        ;;
    windows)
        "$program" "$@" >/dev/null 2>&1 &
        disown 2>/dev/null || true
        ;;
    linux)
        [ -n "${WAYLAND_DISPLAY:-}" ] || die "the Linux version needs a Wayland session such as Hyprland, X11 is not supported"
        if command -v setsid >/dev/null 2>&1; then
            setsid -f "$program" "$@" >/dev/null 2>&1 </dev/null
        else
            nohup "$program" "$@" >/dev/null 2>&1 </dev/null &
        fi
        ;;
    esac
}

run_program() {
    local program=$1
    shift
    case "$PLATFORM" in
    wsl) (cd "$WINDOWS_ROOT" && "$program" "$@") ;;
    *) "$program" "$@" ;;
    esac
}
