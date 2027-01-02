# Security Policy

## Supported Versions

Only the latest release / `main` branch of `tinyasr-dictation` receives fixes.

## Reporting a Vulnerability

Please do **not** open a public GitHub issue for security vulnerabilities.

Instead, report suspected vulnerabilities privately via GitHub's **Security → Advisories → Report a vulnerability** form (Private Vulnerability Reporting) if enabled on this repository. If that option is unavailable, contact the repository owner through their GitHub profile before disclosing details publicly.

Include:
- Steps to reproduce or a minimal proof of concept
- Affected file path or commit SHA
- Expected vs. actual security impact

## Security Model & Scope

- **Offline inference:** Audio is captured locally via `pw-record` and transcribed locally by the Apache-2.0 `tinyasr` engine (fetched from upstream at a pinned commit SHA); no audio or transcript leaves the machine.
- **Temporary files:** Model `.gz` files are decompressed into an atomically created random temp directory (`tempfile::Builder::tempdir()`) and removed when the process exits.
- **Subprocess safety:** Recorder arguments are passed as positional parameters to `sh -c` rather than interpolated into a shell command string; concurrent invocations are serialized with `File::try_lock()`.
- **Model integrity:** `scripts/download-models.sh` verifies SHA-256 checksums for all downloaded model archives before moving them into place.
