#!/bin/sh
set -eu

command_name=ferlie
default_repository=t7spotter/ferlie
repository=$default_repository
version=latest
bin_dir=
uninstall=no
expected_installation=

usage() {
    cat <<USAGE
Usage: sh install.sh [--repo OWNER/REPO] [--version v0.1.0] [--bin-dir DIR]
       sh install.sh --uninstall [--bin-dir DIR]
Installs or upgrades $command_name in a user-local directory.
Release downloads default to $default_repository.
The default is \$XDG_BIN_HOME when set, otherwise \$HOME/.local/bin.
USAGE
}

log() { printf '%s: %s\n' "$command_name" "$*" >&2; }
fail() { log "$*"; exit 1; }

while [ "$#" -gt 0 ]; do
    case "$1" in
        --repo|--version|--bin-dir|--expected-installation)
            [ "$#" -ge 2 ] || fail "$1 needs a value."
            case "$1" in
                --repo) repository=$2 ;;
                --version) version=$2 ;;
                --bin-dir) bin_dir=$2 ;;
                --expected-installation) expected_installation=$2 ;;
            esac
            shift 2 ;;
        --uninstall) uninstall=yes; shift ;;
        --help|-h) usage; exit 0 ;;
        *) fail "Unknown option $1. See --help." ;;
    esac
done

if [ -z "$bin_dir" ]; then
    bin_dir=${XDG_BIN_HOME:-}
    if [ -z "$bin_dir" ]; then
        [ -n "${HOME:-}" ] || fail "Set HOME or provide --bin-dir."
        bin_dir=$HOME/.local/bin
    fi
fi
case "$bin_dir" in
    /*) ;;
    *) bin_dir=$PWD/$bin_dir ;;
esac
destination=$bin_dir/$command_name

if [ -L "$destination" ] || { [ -e "$destination" ] && [ ! -f "$destination" ]; }; then
    fail "Expected a regular file at $destination."
fi
if [ "$uninstall" = yes ]; then
    if [ -f "$destination" ]; then
        rm -- "$destination" || fail "Could not remove $destination."
        printf 'Removed %s\n' "$destination"
    else
        printf '%s is already absent.\n' "$destination"
    fi
    exit 0
fi

case "$(uname -s)" in
    Linux) platform=linux ;;
    Darwin) platform=macos ;;
    *) fail "Unsupported OS: $(uname -s). Builds are available for Linux and macOS." ;;
esac
case "$(uname -m)" in
    x86_64|amd64) arch=x86_64 ;;
    aarch64|arm64) arch=arm64 ;;
    *) fail "Unsupported CPU: $(uname -m). Builds are available for x86_64 and ARM64." ;;
esac

case "$repository" in
    ""|*[!a-zA-Z0-9._/-]*|/*|*/|*/*/*) fail "Provide a GitHub repository as --repo OWNER/REPO." ;;
    */*) ;;
    *) fail "Provide a GitHub repository as --repo OWNER/REPO." ;;
esac
case "$repository" in
    ./?*|../?*|*/.|*/..) fail "Invalid GitHub repository." ;;
esac
case "$version" in
    latest) release="latest/download" ;;
    v[0-9]*)
        case "$version" in *[!a-zA-Z0-9._-]*) fail "Invalid release tag." ;; esac
        release="download/$version" ;;
    *) fail "Use --version latest or a tag such as v0.1.0." ;;
esac
command -v curl >/dev/null 2>&1 || fail "curl is required to download release assets."

digest() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum < "$1"
    else
        shasum -a 256 < "$1"
    fi
}
if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
    fail "A system SHA-256 tool (sha256sum or shasum) is required."
fi

installed_digest() {
    [ -f "$destination" ] && [ ! -L "$destination" ] || fail "Installation changed at $destination."
    case "$platform" in
        linux) identity=$(stat -c '%d:%i' "$destination") ;;
        macos) identity=$(stat -f '%d:%i' "$destination") ;;
    esac || fail "Could not identify $destination."
    [ "$identity" = "$expected_installation" ] || fail "Installation changed at $destination."
    digest "$destination" || fail "Could not hash the existing installation."
}

check_installation() {
    current=$(installed_digest)
    [ "${current%% *}" = "$original" ] || fail "Installation changed at $destination."
}

if [ -n "$expected_installation" ]; then
    original=$(installed_digest)
    original=${original%% *}
fi

mkdir -p -- "$bin_dir" || fail "Cannot create $bin_dir."
stage=$(mktemp -d "$bin_dir/.$command_name.XXXXXXXX") || fail "Cannot stage the install in $bin_dir."
cleanup() {
    rm -f -- "$stage/binary" "$stage/checksum"
    rmdir -- "$stage"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

asset=$platform-$arch
base=https://github.com/$repository/releases/$release
fetch() {
    log "Downloading $1..."
    curl --proto '=https' --proto-redir '=https' -fLS --retry 2 "$3" -o "$2" "$base/$1" ||
        fail "Could not download $1 from $base."
}

progress=--silent
if [ -t 2 ]; then
    progress=--progress-bar
fi

log "Using $repository release $version for $asset."
fetch "$asset.sha256" "$stage/checksum" --silent
expected=$(awk -v asset="$asset" '{
    if (NR == 1 && NF == 2 && length($1) == 64 && $1 ~ /^[0-9a-fA-F]+$/ && ($2 == asset || $2 == "*" asset)) {
        print tolower($1)
    } else { exit 1 }
} END { if (NR != 1) exit 1 }' "$stage/checksum") || fail "Malformed release checksum."
if [ -n "$expected_installation" ] && [ "$original" = "$expected" ]; then
    check_installation
    printf 'Already up to date: %s\n' "$destination"
    exit 0
fi
fetch "$asset" "$stage/binary" "$progress"
log "Verifying SHA-256 checksum..."
actual=$(digest "$stage/binary") || fail "Could not hash the release binary."
actual=${actual%% *}
[ "$expected" = "$actual" ] || fail "Checksum mismatch. The existing installation is intact."
[ ! -d "$destination" ] && [ ! -L "$destination" ] || fail "Install destination changed."
if [ -n "$expected_installation" ]; then
    check_installation
fi
if [ -f "$destination" ]; then
    log "Updating $destination..."
    result=Updated
else
    log "Installing to $destination..."
    result=Installed
fi
chmod 755 "$stage/binary" || fail "Could not set executable permissions."
mv -f -- "$stage/binary" "$destination" || fail "Could not install $destination."
printf '%s %s\n' "$result" "$destination"

case ":${PATH:-}:" in
    *:"$bin_dir":*) ;;
    *)
        escaped=$(printf '%s' "$bin_dir" | sed "s/'/'\\\\''/g")
        printf 'Add this directory to PATH or run the installed binary by its full path.\n'
        printf 'For this shell: export PATH=%s"$PATH"\n' "'$escaped:'"
        ;;
esac
