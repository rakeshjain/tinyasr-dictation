## Summary

<!-- Explain what changed and why. -->

## Type of change

- [ ] Bug fix (`fix`)
- [ ] Feature (`feat`)
- [ ] Documentation (`docs`)
- [ ] Maintenance / CI (`chore`, `ci`, `refactor`, `test`)

## Verification

- [ ] `cargo test --manifest-path cli/Cargo.toml --locked`
- [ ] `cargo build --release --manifest-path cli/Cargo.toml --locked`
- [ ] `bash -n scripts/*.sh` (if scripts were touched)
- [ ] Tested locally on Wayland/PipeWire (if `tinyasr-dictate` was touched)
