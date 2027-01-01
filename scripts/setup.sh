#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

BINDING="<Alt>space"
INSTALL_APT=1
SKIP_SHORTCUT=0
SKIP_TESTS=0
DRY_RUN=0

usage() {
  cat <<EOF
Usage: $0 [options]

End-to-end setup for tinyasr-dictation on Linux (Wayland/PipeWire):
  1. Check/install required system packages (apt on Debian/Ubuntu)
  2. Verify Rust toolchain (rustc >= 1.89)
  3. Download and SHA-256 verify required models (~36 MB)
  4. Run unit tests and build release binaries
  5. Configure the GNOME custom keyboard shortcut (default: <Alt>space)

Options:
  --binding KEY     GNOME shortcut accelerator (default: <Alt>space)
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
  for cmd in curl gzip pw-record wl-copy notify-send setsid ffmpeg sha256sum python3; do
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

check_rust_toolchain() {
  if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1; then
    echo "error: Rust toolchain not found. Install it via https://rustup.rs and re-run." >&2
    exit 1
  fi

  local version_line major minor
  version_line="$(rustc --version | awk '{print $2}')"
  major="$(echo "$version_line" | cut -d. -f1)"
  minor="$(echo "$version_line" | cut -d. -f2)"

  if (( major < 1 || (major == 1 && minor < 89) )); then
    echo "error: rustc >= 1.89 is required (found $version_line). Run: rustup update stable" >&2
    exit 1
  fi

  echo "ok: rustc $version_line"
}

echo "==> Step 1/5: Checking system dependencies"
check_and_install_system_deps

echo "==> Step 2/5: Checking Rust toolchain"
check_rust_toolchain

echo "==> Step 3/5: Downloading and verifying models"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would run $SCRIPT_DIR/download-models.sh $REPO_ROOT/models"
else
  "$SCRIPT_DIR/download-models.sh" "$REPO_ROOT/models"
fi

echo "==> Step 4/5: Running tests and building release binaries"
if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would run cargo test/build --release --manifest-path $REPO_ROOT/cli/Cargo.toml"
else
  if [[ "$SKIP_TESTS" -eq 0 ]]; then
    cargo test --manifest-path "$REPO_ROOT/cli/Cargo.toml"
  fi
  cargo build --release --manifest-path "$REPO_ROOT/cli/Cargo.toml"
fi

echo "==> Step 5/5: Configuring GNOME keyboard shortcut"
if [[ "$SKIP_SHORTCUT" -eq 1 ]]; then
  echo "skip: --skip-shortcut set"
else
  local_args=(--binding "$BINDING" --command "$REPO_ROOT/cli/target/release/tinyasr-dictate")
  if [[ "$DRY_RUN" -eq 1 ]]; then
    local_args+=(--dry-run)
  fi
  "$SCRIPT_DIR/setup-shortcut.sh" "${local_args[@]}"
fi

cat <<EOF

Setup complete.
  Dictation binary: $REPO_ROOT/cli/target/release/tinyasr-dictate
  CLI binary:       $REPO_ROOT/cli/target/release/tinyasr-cli
  Models dir:       $REPO_ROOT/models

Press $BINDING once to start recording, and press again to stop, transcribe, and copy to the clipboard.
EOF
