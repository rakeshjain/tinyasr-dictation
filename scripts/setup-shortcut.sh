#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

NAME="tinyasr-dictate"
BINDING="<Alt>space"
COMMAND_PATH="$REPO_ROOT/cli/target/release/tinyasr-dictate"
DRY_RUN=0

usage() {
  cat <<EOF
Usage: $0 [--binding KEY] [--command PATH] [--dry-run]

Configure an idempotent GNOME custom keyboard shortcut for tinyasr-dictate.

Options:
  --binding KEY    GTK accelerator string (default: <Alt>space)
  --command PATH   Path to tinyasr-dictate binary (default: cli/target/release/tinyasr-dictate)
  --dry-run        Print what would be changed without modifying gsettings
  -h, --help       Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --binding)
      BINDING="${2:?--binding requires a value}"
      shift 2
      ;;
    --command)
      COMMAND_PATH="${2:?--command requires a value}"
      shift 2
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

if ! command -v gsettings >/dev/null 2>&1; then
  echo "skip: gsettings not found (not a GNOME session?)"
  exit 0
fi

SCHEMA_ROOT="org.gnome.settings-daemon.plugins.media-keys"
SCHEMA_ITEM="org.gnome.settings-daemon.plugins.media-keys.custom-keybinding"
BASE_PATH="/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings"

if ! gsettings list-schemas | grep -qx "$SCHEMA_ROOT"; then
  echo "skip: GNOME media-keys schema unavailable"
  exit 0
fi

current_raw="$(gsettings get "$SCHEMA_ROOT" custom-keybindings)"

# Extract existing paths cleanly using Python (avoids fragile shell parsing of GVariant arrays).
selection="$(python3 - "$current_raw" "$NAME" "$COMMAND_PATH" "$BASE_PATH" <<'PY'
import ast, sys

raw, target_name, target_cmd, base_path = sys.argv[1:5]
cleaned = raw.strip()
if cleaned.startswith("@as"):
    paths = []
else:
    paths = list(ast.literal_eval(cleaned))

import subprocess

existing_path = None
used_indices = set()
for path in paths:
    if path.startswith(base_path + "/custom") and path.endswith("/"):
        suffix = path[len(base_path + "/custom"):-1]
        if suffix.isdigit():
            used_indices.add(int(suffix))
    schema = f"org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:{path}"
    try:
        name = subprocess.check_output(["gsettings", "get", schema, "name"], text=True).strip().strip("'")
        cmd = subprocess.check_output(["gsettings", "get", schema, "command"], text=True).strip().strip("'")
    except subprocess.CalledProcessError:
        continue
    if name == target_name or cmd == target_cmd:
        existing_path = path
        break

if existing_path:
    chosen = existing_path
    new_paths = paths
else:
    idx = 0
    while idx in used_indices:
        idx += 1
    chosen = f"{base_path}/custom{idx}/"
    new_paths = paths + [chosen]

formatted = "[" + ", ".join(f"'{p}'" for p in new_paths) + "]"
print(chosen)
print(formatted)
PY
)"

target_path="$(printf '%s\n' "$selection" | sed -n '1p')"
updated_list="$(printf '%s\n' "$selection" | sed -n '2p')"
item_schema="$SCHEMA_ITEM:$target_path"

if [[ "$DRY_RUN" -eq 1 ]]; then
  echo "dry-run: would set $SCHEMA_ROOT custom-keybindings to $updated_list"
  echo "dry-run: would set $item_schema name='$NAME' binding='$BINDING' command='$COMMAND_PATH'"
  exit 0
fi

gsettings set "$SCHEMA_ROOT" custom-keybindings "$updated_list"
gsettings set "$item_schema" name "$NAME"
gsettings set "$item_schema" command "$COMMAND_PATH"
gsettings set "$item_schema" binding "$BINDING"

echo "configured GNOME shortcut: $BINDING -> $COMMAND_PATH ($target_path)"
