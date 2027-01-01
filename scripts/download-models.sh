#!/usr/bin/env bash
set -euo pipefail

MODELS_DIR="${1:-models}"
BASE_URL="https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models"

declare -A MODEL_SHA256=(
  ["en-ru-uk.tzf.gz"]="5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"
  ["silero_vad.onnx.gz"]="4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"
  ["tinypar.tpar.gz"]="cc84c450dd4e4fd84932e09f1e4154cced22ce2026a2e949d26ceeca072a4d50"
)

verify_sha256() {
  local file_path="$1"
  local expected="$2"
  local actual
  actual="$(sha256sum "$file_path" | awk '{print $1}')"
  [[ "$actual" == "$expected" ]]
}

mkdir -p "$MODELS_DIR"

for file in en-ru-uk.tzf.gz silero_vad.onnx.gz tinypar.tpar.gz; do
  dest="$MODELS_DIR/$file"
  expected="${MODEL_SHA256[$file]}"

  if [[ -f "$dest" ]]; then
    if verify_sha256 "$dest" "$expected"; then
      echo "verified existing: $dest"
      continue
    fi
    echo "checksum mismatch for existing $dest; re-downloading..."
  fi

  echo "downloading $file..."
  tmp="$dest.tmp"
  rm -f "$tmp"
  curl -fsSL "$BASE_URL/$file" -o "$tmp"

  if ! verify_sha256 "$tmp" "$expected"; then
    actual="$(sha256sum "$tmp" | awk '{print $1}')"
    rm -f "$tmp"
    echo "error: SHA-256 mismatch for $file (expected $expected, got $actual)" >&2
    exit 1
  fi

  mv "$tmp" "$dest"
  echo "verified: $dest"
done

echo "done: all models downloaded and verified in $MODELS_DIR"
