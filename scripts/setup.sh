#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

BINDING="<Alt>space"
INSTALL_APT=1
INSTALL_RUST=0
SKIP_SHORTCUT=0
SKIP_TESTS=0
DRY_RUN=0
RUST_READY=0

usage() {
  cat <<EOF
Usage: $0 [options]

End-to-end setup for tinyasr-dictation on Linux (Wayland/PipeWire):
  1. Check/install required system packages (apt on Debian/Ubuntu)
  2. Verify Rust toolchain (rustc >= 1.89), optionally installing via rustup
  3. Fetch upstream tinyasr source at pinned commit (~1.7 MB, sparse clone)
  4. Download and SHA-256 verify required models (~36 MB)
  5. Run unit tests and build release binaries (when Rust >= 1.89 is ready)
  6. Configure the GNOME custom keyboard shortcut (default: <Alt>space)

Options:
  --binding KEY     GNOME shortcut accelerator (default: <Alt>space)
  --install-rust    Install or update Rust via rustup without prompting
  --no-apt          Do not run sudo apt-get install for missing packages
  --skip-shortcut   Skip GNOME keyboard shortcut configuration
  --skip-tests      Skip cargo test
  --dry-run         Print steps without installing packages or modifying gsettings
  -h, --help        Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --binding)
      BINDING="${2:?--binding requires a value}"
      shift 2
      ;;
    --install-rust)
      INSTALL_RUST=1
      shift
      ;;
    --no-apt)
      INSTALL_APT=0
      shift
      ;;
    --skip-shortcut)
      SKIP_SHORTCUT=1
      shift
      ;;
    --skip-tests)
      SKIP_TESTS=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

check_and_install_system_deps() {
  local -a missing_pkgs=()
  local -A cmd_to_pkg=(
    ["curl"]="curl"
    ["git"]="git"
    ["gzip"]="gzip"
    ["pw-record"]="pipewire-bin"
    ["wl-copy"]="wl-clipboard"
    ["notify-send"]="libnotify-bin"
    ["setsid"]="util-linux"
    ["ffmpeg"]="ffmpeg"
    ["sha256sum"]="coreutils"
    ["python3"]="python3"
  )

  local cmd pkg
  for cmd in curl git gzip pw-record wl-copy notify-send setsid ffmpeg sha256sum python3; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
      pkg="${cmd_to_pkg[$cmd]}"
      if [[ ! " ${missing_pkgs[*]} " == *" $pkg "* ]]; then
        missing_pkgs+=("$pkg")
      fi
    fi
  done

  if [[ "${#missing_pkgs[@]}" -eq 0 ]]; then
    echo "ok: system dependencies present"
    return
  fi

  echo "missing system packages: ${missing_pkgs[*]}"
  if [[ "$INSTALL_APT" -eq 0 ]]; then
    echo "error: --no-apt set; install the packages above and re-run." >&2
    exit 1
  fi
  if ! command -v apt-get >/dev/null 2>&1; then
    echo "error: apt-get not available; install the packages above manually." >&2
    exit 1
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "dry-run: would run sudo apt-get update && sudo apt-get install -y ${missing_pkgs[*]}"
    return
  fi

  sudo apt-get update
  sudo apt-get install -y "${missing_pkgs[@]}"
}

rustc_meets_minimum() {
  if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1; then
    return 1
  fi
  local version_line major minor
  version_line="$(rustc --version | awk '{print $2}')"
  major="$(echo "$version_line" | cut -d. -f1)"
  minor="$(echo "$version_line" | cut -d. -f2)"
  (( major > 1 || (major == 1 && minor >= 89) ))
}

install_or_update_rust() {
  if command -v rustup >/dev/null 2>&1; then
    if [[ "$DRY_RUN" -eq 1 ]]; then
      echo "dry-run: would run rustup update stable"
      RUST_READY=1
      return
    fi
    rustup update stable
  else
    if [[ "$DRY_RUN" -eq 1 ]]; then
      echo "dry-run: would install rustup from https://sh.rustup.rs and source \$HOME/.cargo/env"
      RUST_READY=1
      return
    fi
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1091
    if [[ -f "$HOME/.cargo/env" ]]; then
      source "$HOME/.cargo/env"
    fi
  fi

  if rustc_meets_minimum; then
    echo "ok: rustc $(rustc --version | awk '{print $2}')"
    RUST_READY=1
  else
    echo "warning: Rust setup completed, but rustc >= 1.89 is still not on PATH; skipping build step." >&2
    RUST_READY=0
  fi
}

check_rust_toolchain() {
  if rustc_meets_minimum; then
    echo "ok: rustc $(rustc --version | awk '{print $2}')"
    RUST_READY=1
    return
  fi

  local found_msg="Rust toolchain not found"
  if command -v rustc >/dev/null 2>&1; then
    found_msg="Found rustc $(rustc --version | awk '{print $2}'), but >= 1.89 is required"
  fi

  echo "$found_msg (only needed for Step 5: tests and building the binaries)."

  if [[ "$INSTALL_RUST" -eq 1 ]]; then
    install_or_update_rust
    return
  fi

  if [[ -t 0 ]]; then
    echo "Note: answering 'n' only skips Rust setup — the rest of the script will keep running."
    local reply
    read -r -p "Install/update Rust via rustup now? [y/N] " reply
    case "$reply" in
      [yY]|[yY][eE][sS])
        install_or_update_rust
        ;;
      *)
        echo "skip: skipping Rust setup only — continuing with models and shortcut setup."
        echo "      (Step 5 tests/build will be skipped until Rust >= 1.89 is installed.)"
        RUST_READY=0
        ;;
    esac
  else
    echo "skip: non-interactive shell and --install-rust not set; skipping Rust setup only."
    echo "      Continuing with models and shortcut setup (Step 5 tests/build will be skipped)."
    echo "      Re-run with --install-rust, or install manually from https://rustup.rs."
    RUST_READY=0
  fi
}

echo "==> Step 1/6: Checking system dependencies"
check_and_install_system_deps

echo "==> Step 2/6: Checking Rust toolchain"
check_rust_toolchain

echo "==> Step 3/6: Fetching upstream tinyasr source"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would run $SCRIPT_DIR/fetch-tinyasr.sh $REPO_ROOT/vendor/tinyasr"
else
  "$SCRIPT_DIR/fetch-tinyasr.sh" "$REPO_ROOT/vendor/tinyasr"
fi

echo "==> Step 4/6: Downloading and verifying models"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would run $SCRIPT_DIR/download-models.sh $REPO_ROOT/models"
else
  "$SCRIPT_DIR/download-models.sh" "$REPO_ROOT/models"
fi

echo "==> Step 5/6: Running tests and building release binaries"
if [[ "$RUST_READY" -eq 0 ]]; then
  echo "skip: Rust >= 1.89 not ready; skipping tests and build."
  echo "      After installing Rust, run: cargo build --release --manifest-path $REPO_ROOT/cli/Cargo.toml"
elif [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would run cargo test/build --release --manifest-path $REPO_ROOT/cli/Cargo.toml"
else
  if [[ "$SKIP_TESTS" -eq 0 ]]; then
    cargo test --manifest-path "$REPO_ROOT/cli/Cargo.toml"
  fi
  cargo build --release --manifest-path "$REPO_ROOT/cli/Cargo.toml"
fi

echo "==> Step 6/6: Configuring GNOME keyboard shortcut"
if [[ "$SKIP_SHORTCUT" -eq 1 ]]; then
  echo "skip: --skip-shortcut set"
else
  shortcut_args=(--binding "$BINDING" --command "$REPO_ROOT/cli/target/release/tinyasr-dictate")
  if [[ "$DRY_RUN" -eq 1 ]]; then
    shortcut_args+=(--dry-run)
  fi
  "$SCRIPT_DIR/setup-shortcut.sh" "${shortcut_args[@]}"
fi

if [[ "$RUST_READY" -eq 1 ]]; then
  cat <<EOF

Setup complete.
  Dictation binary: $REPO_ROOT/cli/target/release/tinyasr-dictate
  CLI binary:       $REPO_ROOT/cli/target/release/tinyasr-cli
  Models dir:       $REPO_ROOT/models

Press $BINDING once to start recording, and press again to stop, transcribe, and copy to the clipboard.
EOF
else
  cat <<EOF

Setup finished (Rust setup and build were skipped).
  Models dir: $REPO_ROOT/models
  Shortcut:   configured for $BINDING (will work once the binary is built)

Install Rust >= 1.89 (or re-run ./scripts/setup.sh --install-rust) and build:
  cargo build --release --manifest-path $REPO_ROOT/cli/Cargo.toml
EOF
fi
