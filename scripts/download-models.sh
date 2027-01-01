#!/usr/bin/env bash
set -euo pipefail

MODELS_DIR="${1:-models}"
BASE_URL="https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models"

mkdir -p "$MODELS_DIR"

for file in en-ru-uk.tzf.gz silero_vad.onnx.gz tinypar.tpar.gz; do
  dest="$MODELS_DIR/$file"
  if [[ -f "$dest" ]]; then
    echo "already exists: $dest"
    continue
  fi
  echo "downloading $file..."
  curl -fsSL "$BASE_URL/$file" -o "$dest.tmp"
  mv "$dest.tmp" "$dest"
done

echo "done: models saved in $MODELS_DIR"
