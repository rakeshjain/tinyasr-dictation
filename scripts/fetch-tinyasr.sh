#!/usr/bin/env bash
set -euo pipefail

DEST_DIR="${1:-vendor/tinyasr}"
TINYASR_REPO="https://github.com/dkaraush/tinyasr.git"
TINYASR_REV="caecfc07cc1ebc5cc13337642ae7641c56455a6d"

if [[ -f "$DEST_DIR/Cargo.toml" && -d "$DEST_DIR/src" && -d "$DEST_DIR/.git" ]]; then
  current_rev="$(git -C "$DEST_DIR" rev-parse HEAD 2>/dev/null || true)"
  if [[ "$current_rev" == "$TINYASR_REV" ]]; then
    echo "ok: tinyasr already fetched at ${TINYASR_REV:0:7} ($DEST_DIR)"
    exit 0
  fi
  echo "updating tinyasr from ${current_rev:0:7} to ${TINYASR_REV:0:7}..."
fi

parent_dir="$(dirname "$DEST_DIR")"
mkdir -p "$parent_dir"

tmp_dir="$(mktemp -d "$parent_dir/.tinyasr-fetch.XXXXXX")"
cleanup() {
  rm -rf "$tmp_dir"
}
trap cleanup EXIT

echo "fetching upstream tinyasr (${TINYASR_REV:0:7}, sparse blobless clone)..."
git -C "$tmp_dir" init -q
git -C "$tmp_dir" remote add origin "$TINYASR_REPO"
git -C "$tmp_dir" sparse-checkout init --no-cone
git -C "$tmp_dir" sparse-checkout set /Cargo.toml /LICENSE /README.md /src/ /include/
git -C "$tmp_dir" fetch --depth=1 --filter=blob:none -q origin "$TINYASR_REV"
git -C "$tmp_dir" checkout --detach -q FETCH_HEAD

fetched_rev="$(git -C "$tmp_dir" rev-parse HEAD)"
if [[ "$fetched_rev" != "$TINYASR_REV" ]]; then
  echo "error: fetched revision mismatch (expected $TINYASR_REV, got $fetched_rev)" >&2
  exit 1
fi

rm -rf "$DEST_DIR"
mv "$tmp_dir" "$DEST_DIR"
trap - EXIT

echo "ok: tinyasr ${TINYASR_REV:0:7} ready in $DEST_DIR"
