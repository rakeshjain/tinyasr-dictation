<div align="center">
  <img src="assets/logo.svg" alt="tinyasr-dictation logo" width="56" height="56">
  <h1>tinyasr-dictation</h1>
  <p>Offline push-to-talk dictation and CLI transcription for Linux (Wayland/PipeWire), powered by the pure-Rust <a href="https://github.com/dkaraush/tinyasr">tinyasr</a> engine.</p>

  <p>
    <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-14b8a6"></a>
    <a href="https://github.com/rakeshjain/tinyasr-dictation/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/rakeshjain/tinyasr-dictation/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  </p>

  <p>
    <a href="#quickstart">Quickstart</a> ·
    <a href="#how-it-works">How it works</a> ·
    <a href="#usage">Usage</a> ·
    <a href="#troubleshooting">Troubleshooting</a> ·
    <a href="CONTRIBUTING.md">Contributing</a> ·
    <a href="SECURITY.md">Security</a>
  </p>
</div>

---

**Status:** `v0.1.0` · **Platform:** Linux (Wayland + PipeWire, GNOME shortcut helper) · **Default model:** English (`en-ru-uk.tzf.gz`, ~36 MB total with VAD + paragraph model)

No cloud API, no background daemon, and no audio leaves your machine.

## Quickstart

```bash
git clone https://github.com/rakeshjain/tinyasr-dictation.git
cd tinyasr-dictation
./scripts/setup.sh
```

`scripts/setup.sh` runs six idempotent steps:

1. Checks/installs required system packages via `apt-get` on Debian/Ubuntu (pass `--no-apt` to skip).
2. Verifies `rustc >= 1.89` (needed for `File::try_lock`); if missing or older, prompts to install/update via `rustup` (pass `--install-rust` for non-interactive setup; answering `n` only skips Rust setup and the build step while completing models and shortcut setup).
3. Fetches the upstream `tinyasr` Rust source at a pinned commit into `vendor/tinyasr/` (~1.7 MB via sparse blobless clone, avoiding the ~2 GB model history in upstream git).
4. Downloads and SHA-256 verifies the 3 required model files from Hugging Face (~36 MB).
5. Runs unit tests and builds release binaries (`tinyasr-dictate` and `tinyasr-cli`).
6. Idempotently binds `<Alt>space` in GNOME to `cli/target/release/tinyasr-dictate` (use `--binding '<Super>d'` to customize or `--skip-shortcut` to skip).

Preview without making changes:

```bash
./scripts/setup.sh --dry-run
```

## How It Works

```mermaid
flowchart LR
    Key["Alt+Space"] --> Dictate["tinyasr-dictate (lock + 600 ms debounce)"]
    Dictate -- "1st press" --> Rec["pw-record (16 kHz mono f32)"]
    Rec --> Raw["$XDG_STATE_HOME/tinyasr-dictate/audio.raw"]
    Dictate -- "2nd press" --> Stop["SIGTERM + decode"]
    Raw --> Stop
    Stop --> Engine["tinyasr engine (local CPU)"]
    Engine --> Clip["wl-copy (clipboard)"]
    Engine --> Toast["notify-send (notification)"]
```

## Binaries

| Binary | Purpose |
|---|---|
| `tinyasr-dictate` | Push-to-talk toggle: records via `pw-record` (PipeWire default source), transcribes locally, copies non-empty text to the clipboard (`wl-copy`), notifies (`notify-send`), and logs compact session stats to stderr/journal. |
| `tinyasr-cli` | Transcribes any audio or video file (decoded via `ffmpeg`) with optional SRT subtitle export. |

## Usage

### Push-to-talk dictation (`tinyasr-dictate`)

- **First press** (`Alt+Space` by default): starts recording from your default PipeWire microphone and shows a notification.
- **Second press:** stops recording, transcribes locally, copies the result to the clipboard, and shows the text in a notification.
- Inspect flags with `./cli/target/release/tinyasr-dictate --help` or `--version`.

Sample verified session output in `journalctl --user` (measured on a laptop CPU, 23.89 s audio):

```text
captured 23.89s (382266 samples, rms=0.01730, peak=0.12368)
transcribed 27 words in 2.79s
```

### File transcription (`tinyasr-cli`)

```bash
./cli/target/release/tinyasr-cli input.mp4 --srt output.srt
```

Actual `--help` output:

```text
Usage: tinyasr-cli <input> [--lang CODE] [--srt PATH] [--model-dir DIR] [--beam N] [--threads N]

Transcribe an audio or video file with tinyasr (English model by default).

Arguments:
  <input>        Audio or video file to transcribe (any ffmpeg-supported format).

Options:
  --lang CODE    Language code (default: en).
  --srt PATH     Write SRT subtitles to PATH using the word timestamps.
  --model-dir DIR Directory holding the .gz model files (default: models).
  --beam N       Beam width for decoding (default: 4; 1 = greedy, fastest).
  --threads N    CPU threads to use (default: number of available cores).
  --help         Show this help.
```

## Prerequisites

- Linux with Wayland + PipeWire (`pw-record`)
- Rust toolchain (`rustc >= 1.89`, edition 2024)
- `wl-copy` (`wl-clipboard`), `notify-send` (`libnotify-bin`), `gzip`, `curl`, `setsid` (`util-linux`), `sha256sum` (`coreutils`), `python3`
- `ffmpeg` (for `tinyasr-cli`)

## Verification

```bash
./scripts/fetch-tinyasr.sh
cargo test --manifest-path cli/Cargo.toml --locked
cargo build --release --manifest-path cli/Cargo.toml --locked
bash -n scripts/*.sh
```

## Troubleshooting

- **Paste works in GUI editors but not in your terminal:** Linux terminals (including Ptyxis and GNOME Terminal) reserve `Ctrl+V` as a control key. Use **`Ctrl+Shift+V`** (or `Shift+Insert` / right-click → Paste).
- **Check dictation logs:** `journalctl --user -n 30 --no-pager | grep -i tinyasr`
- **No speech detected / quiet mic:** check the active input source and level with `wpctl status` and `wpctl get-volume @DEFAULT_AUDIO_SOURCE@`.
- **Clear stale recorder state:** `pkill -f 'pw-record.*tinyasr-dictate/audio.raw'; rm -f ~/.local/state/tinyasr-dictate/{pid,audio.raw,recorder.log}`

## Limitations

- Targets **Linux + Wayland + PipeWire** (uses `/proc`, `setsid`, `pw-record`, `wl-copy`, `notify-send`). X11, macOS, and Windows are not supported.
- Delivers text via the clipboard (`wl-copy`) rather than synthetic keystroke injection, which Mutter/Wayland blocks.
- `tinyasr-dictate` currently defaults to English (`en` / `en-ru-uk.tzf.gz`).
- Model `.gz` files are decompressed to a temporary directory on each run.

## Repository Layout

```text
assets/
  logo.svg                 # project icon mark
  social-preview.svg       # 1280x640 social preview source
LICENSE                    # Apache-2.0 license
cli/
  Cargo.toml               # tinyasr-cli & tinyasr-dictate crate
  Cargo.lock
  src/lib.rs               # model loading, ffmpeg decode, transcription, SRT
  src/bin/cli.rs           # file/video transcription CLI
  src/bin/dictate.rs       # push-to-talk Wayland/PipeWire dictation
scripts/
  setup.sh                 # end-to-end installer (deps, Rust, engine, models, build, shortcut)
  fetch-tinyasr.sh         # fetches pinned upstream tinyasr source into vendor/tinyasr (~1.7 MB)
  download-models.sh       # fetches & SHA-256 verifies models (~36 MB)
  setup-shortcut.sh        # idempotent GNOME custom shortcut configurator
```

Both upstream engine sources (`vendor/tinyasr/`) and model weights (`models/`) are excluded from Git and fetched on demand.

## Documentation & Governance

- [CHANGELOG.md](CHANGELOG.md) — release history
- [CONTRIBUTING.md](CONTRIBUTING.md) — development workflow & conventions
- [SECURITY.md](SECURITY.md) — vulnerability reporting & security model
- [LICENSE](LICENSE) — Apache License 2.0

## Attribution

Core speech recognition engine is fetched at build time from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) (pinned commit `caecfc0`) under the Apache-2.0 license.
