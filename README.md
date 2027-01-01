# tinyasr-dictation

Offline push-to-talk dictation and file transcription on Linux (Wayland/PipeWire), powered by the pure-Rust [tinyasr](https://github.com/dkaraush/tinyasr) engine (Apache-2.0).

## Binaries

- **`tinyasr-dictate`** — push-to-talk toggle backed by `pw-record` (PipeWire default mic), clipboard copy (`wl-copy`), and desktop notifications (`notify-send`). Includes an exclusive lock file and 600 ms debounce guard to prevent key-repeat races.
- **`tinyasr-cli`** — transcribe any audio/video file (via `ffmpeg`) with optional SRT subtitle export.

## Repository Layout

```text
Cargo.toml                 # vendored tinyasr library crate (zero external deps)
LICENSE                    # Apache-2.0 license (upstream tinyasr)
src/                       # tinyasr inference engine
cli/
  Cargo.toml               # tinyasr-cli & tinyasr-dictate crate
  Cargo.lock
  src/lib.rs               # model loading, ffmpeg decode, transcription, SRT
  src/bin/cli.rs           # file/video transcription CLI
  src/bin/dictate.rs       # push-to-talk Wayland/PipeWire dictation
scripts/
  download-models.sh       # fetches required English/VAD/paragraph models (~36 MB)
```

Model weights are intentionally excluded from Git. `scripts/download-models.sh` fetches only the three files needed for English dictation (`en-ru-uk.tzf.gz`, `silero_vad.onnx.gz`, and `tinypar.tpar.gz`) from Hugging Face.

## Requirements

- Rust toolchain (edition 2024; `rustc >= 1.89` for `File::try_lock`)
- PipeWire with `pw-record` (for `tinyasr-dictate`)
- `wl-copy` (from `wl-clipboard`) and `notify-send` (from `libnotify-bin`)
- `gzip` (to decompress model files at runtime)
- `ffmpeg` (for `tinyasr-cli`)
- `curl` (for `scripts/download-models.sh`)

## Setup

```bash
./scripts/download-models.sh
cargo test --manifest-path cli/Cargo.toml
cargo build --release --manifest-path cli/Cargo.toml
```

Binaries are written to `cli/target/release/tinyasr-dictate` and `cli/target/release/tinyasr-cli`.

## Usage

### Push-to-talk dictation (`tinyasr-dictate`)

Bind `<repo>/cli/target/release/tinyasr-dictate` to a GNOME custom keyboard shortcut (e.g. `Alt+Space`):

- **First press:** starts recording from your default PipeWire microphone and shows a notification.
- **Second press:** stops recording, transcribes locally, copies the result to the clipboard, and shows the text in a notification.

### File transcription (`tinyasr-cli`)

```bash
./cli/target/release/tinyasr-cli input.mp4 --srt output.srt
```

Run `./cli/target/release/tinyasr-cli --help` for all options.

## Attribution

Core speech recognition engine in `src/` and `LICENSE` are from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) under the Apache-2.0 license.
