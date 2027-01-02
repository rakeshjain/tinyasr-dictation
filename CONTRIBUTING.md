# Contributing

Thank you for helping improve `tinyasr-dictation`.

## Local Development

```bash
./scripts/fetch-tinyasr.sh
./scripts/download-models.sh
cargo test --manifest-path cli/Cargo.toml --locked
cargo build --release --manifest-path cli/Cargo.toml --locked
bash -n scripts/*.sh
```

Requires Rust `>= 1.89` (edition 2024). See [README.md](README.md) for system prerequisites.

## Workflow

1. Branch from `main` using a lowercase hyphenated name (`feat/...`, `fix/...`, `docs/...`, `chore/...`).
2. Keep changes focused and add unit tests for new logic.
3. Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat(scope): subject`, `fix(scope): subject`, etc.).
4. Open a pull request against `main` and ensure CI passes before merging.

## Reporting Bugs & Security Issues

- Bugs and enhancements: open an issue using the repository templates.
- Security vulnerabilities: follow [SECURITY.md](SECURITY.md) — do not file public issues.

## Upstream Engine

The pure-Rust inference engine is fetched into `vendor/tinyasr/` (gitignored) from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0) by `scripts/fetch-tinyasr.sh` at a pinned commit SHA. Prefer submitting core model or decoder changes upstream rather than diverging locally.
