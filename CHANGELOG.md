# Changelog

All notable changes to `tinyasr-dictation` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2027-01-01

### Added
- Standalone minimal repository bundling the Apache-2.0 `tinyasr` inference engine (`src/`) with `tinyasr-dictate` and `tinyasr-cli` (`cli/`).
- Push-to-talk dictation binary (`tinyasr-dictate`) using `pw-record` (PipeWire default source), `wl-copy`, `notify-send`, exclusive `File::try_lock()` locking, and 600 ms key-repeat debounce.
- `--help` and `--version` flags for `tinyasr-dictate`.
- Compact per-session journal stats (`captured X.XXs`, `rms`, `peak`, and `transcribed W words in Y.YYs`) without persisting raw audio files.
- One-command setup workflow (`scripts/setup.sh`) with optional `--install-rust` / interactive prompt (declining skips only Rust setup and build), `scripts/download-models.sh` with SHA-256 verification against Hugging Face checksums, and idempotent `scripts/setup-shortcut.sh`.
- GitHub Actions CI (`cargo test`, release build, CLI flag checks, `bash -n`, `shellcheck`, setup dry-run), Dependabot configuration, issue/PR templates, `SECURITY.md`, `CONTRIBUTING.md`, SVG mark, and social preview asset.

### Fixed
- `srt_entries()` now includes sentence-ending words (`.`, `?`, `!`) at the end of the current subtitle cue instead of starting the next cue.
- Removed unused `DICTATE_MAX_SEC` constant from `cli/src/lib.rs`.
- Filtered benign output-path stderr line from `pw-record` failure messages.
