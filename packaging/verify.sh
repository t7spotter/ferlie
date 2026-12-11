#!/bin/sh
# Installs Ferlie through one distribution channel and runs it.
# Usage: verify.sh CHANNEL VERSION   (from a checkout of the release tag)
set -eu

channel=$1
version=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_ANALYTICS=1

retry() { # Registries take a moment to show a new release.
    n=0
    until "$@"; do
        n=$((n + 1))
        [ "$n" -lt 12 ] || return 1
        echo "Retrying in 30 seconds..." >&2
        sleep 30
    done
}

# Runs the installed binary: version, a real terminal session, and the update hand-off.
check() {
    bin=$1
    manager=$2
    [ "$("$bin" --version)" = "ferlie $version" ]
    [ "$(head -c 2 "$bin")" != "#!" ] || { echo "$bin is a script, not the native binary." >&2; exit 1; }
    # Managed copies never check for updates, so skip the update-check tests.
    python3 tests/pty_editor.py "$bin" \
        EditorPTY.test_signal_restores_terminal_and_recovers_dirty_text \
        EditorPTY.test_terminal_hangup_exits_and_recovers_dirty_text \
        EditorPTY.test_keyboard_unicode_crlf_paste_and_selection_delete \
        EditorPTY.test_drag_copy_cut_internal_paste_and_undo \
        EditorPTY.test_input_bursts_are_not_lost
    if message=$("$bin" --update 2>&1); then
        echo "A package-managed copy must not update itself." >&2
        exit 1
    fi
    case $message in
        *"managed by $manager"*) ;;
        *) echo "Unexpected update message: $message" >&2; exit 1 ;;
    esac
    echo "ok: $channel $bin"
}

brew_path() {
    if ! command -v brew > /dev/null 2>&1 && [ -x /home/linuxbrew/.linuxbrew/bin/brew ]; then
        eval "$(/home/linuxbrew/.linuxbrew/bin/brew shellenv)"
    fi
}

case $channel in
    wheel-file)
        python3 -m venv "$work/venv"
        "$work/venv/bin/pip" install --no-index --find-links out/wheels "ferlie==$version"
        check "$work/venv/bin/ferlie" "your Python package manager"
        # pip --user puts the script in a shared bin folder, beside the standalone installer's.
        PYTHONUSERBASE="$work/user" python3 -m pip install --user --break-system-packages --no-index --find-links out/wheels "ferlie==$version"
        check "$work/user/bin/ferlie" "your Python package manager"
        ;;
    formula-file)
        brew_path
        brew tap-new --no-git local/ferlie
        cp out/ferlie.rb "$(brew --repository local/ferlie)/Formula/ferlie.rb"
        brew install local/ferlie/ferlie
        brew test local/ferlie/ferlie
        check "$(brew --prefix)/bin/ferlie" Homebrew
        brew uninstall ferlie
        [ ! -e "$(brew --prefix)/bin/ferlie" ]
        ;;
    homebrew)
        brew_path
        retry brew install t7spotter/ferlie/ferlie
        check "$(brew --prefix)/bin/ferlie" Homebrew
        brew uninstall ferlie
        ;;
    cargo-binstall)
        curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash
        # Allow only the prebuilt-binary strategy, so a missing asset fails instead of compiling.
        retry cargo binstall --no-confirm --strategies crate-meta-data "ferlie@$version"
        check "${CARGO_HOME:-$HOME/.cargo}/bin/ferlie" Cargo
        cargo uninstall ferlie
        ;;
    pipx)
        python3 -m venv "$work/tools"
        "$work/tools/bin/pip" install --quiet pipx
        export PIPX_HOME="$work/pipx" PIPX_BIN_DIR="$work/bin"
        retry "$work/tools/bin/pipx" install "ferlie==$version"
        check "$work/pipx/venvs/ferlie/bin/ferlie" "your Python package manager"
        "$work/tools/bin/pipx" uninstall ferlie
        ;;
    uvx)
        python3 -m venv "$work/tools"
        "$work/tools/bin/pip" install --quiet uv
        export UV_CACHE_DIR="$work/cache" UV_TOOL_DIR="$work/uv" UV_TOOL_BIN_DIR="$work/bin"
        uv="$work/tools/bin/uv"
        retry "$uv" tool run "ferlie@$version" --version | grep -qx "ferlie $version"
        retry "$uv" tool install "ferlie==$version"
        check "$work/uv/ferlie/bin/ferlie" "your Python package manager"
        "$uv" tool uninstall ferlie
        ;;
    mise)
        curl -fsSL https://mise.run | MISE_INSTALL_PATH="$work/mise" sh
        export MISE_DATA_DIR="$work/mise-data" MISE_CONFIG_DIR="$work/mise-config"
        # The release assets are named by platform, so tell mise which file to run.
        retry "$work/mise" use -g "github:t7spotter/ferlie[bin=ferlie]@$version"
        check "$("$work/mise" which ferlie)" mise
        ;;
    *)
        echo "Unknown channel: $channel" >&2
        exit 2
        ;;
esac
