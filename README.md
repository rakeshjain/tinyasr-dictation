# tinyasr-dictation

Offline push-to-talk dictation and file transcription on Linux (Wayland/PipeWire), powered by the pure-Rust [tinyasr](https://github.com/dkaraush/tinyasr) engine (Apache-2.0).

## Quickstart (one command)

```bash
git clone https://github.com/rakeshjain/tinyasr-dictation.git
cd tinyasr-dictation
./scripts/setup.sh
```

`scripts/setup.sh`:
1. Checks/installs required system packages via `apt-get` on Debian/Ubuntu (pass `--no-apt` to skip)
2. Verifies `rustc >= 1.89` (needed for `File::try_lock`); if missing/older, prompts to install/update via `rustup` (pass `--install-rust` to skip the prompt; choosing `n` only skips Rust setup and the build step while finishing models and shortcut setup)
3. Downloads and SHA-256 verifies the 3 required English/VAD/paragraph models (~36 MB) from Hugging Face
4. Runs unit tests and builds release binaries (`tinyasr-dictate` and `tinyasr-cli`) when Rust is ready
5. Idempotently binds `<Alt>space` in GNOME to `cli/target/release/tinyasr-dictate` (pass `--binding '<Super>d'` to customize or `--skip-shortcut` to skip)

Use `./scripts/setup.sh --dry-run` to preview without installing packages or changing `gsettings`.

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
  setup.sh                 # end-to-end installer (deps, models, build, shortcut)
  download-models.sh       # fetches & SHA-256 verifies models (~36 MB)
  setup-shortcut.sh        # idempotent GNOME custom shortcut configurator
```

Model weights are intentionally excluded from Git. `scripts/download-models.sh` fetches only the three files needed for English dictation (`en-ru-uk.tzf.gz`, `silero_vad.onnx.gz`, and `tinypar.tpar.gz`) from Hugging Face and checks their SHA-256 hashes.

## Requirements

- Linux with Wayland + PipeWire (`pw-record`)
- Rust toolchain (edition 2024; `rustc >= 1.89`)
- `wl-copy` (`wl-clipboard`), `notify-send` (`libnotify-bin`), `gzip`, `curl`, `setsid` (`util-linux`), `sha256sum` (`coreutils`), `python3`
- `ffmpeg` (for `tinyasr-cli`)

## Usage

### Push-to-talk dictation (`tinyasr-dictate`)

- **First press** (`Alt+Space` by default): starts recording from your default PipeWire microphone and shows a notification.
- **Second press:** stops recording, transcribes locally, copies the result to the clipboard, and shows the text in a notification.

### File transcription (`tinyasr-cli`)

```bash
./cli/target/release/tinyasr-cli input.mp4 --srt output.srt
```

Run `./cli/target/release/tinyasr-cli --help` for all options.

## Attribution

Core speech recognition engine in `src/` and `LICENSE` are from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) under the Apache-2.0 license.
