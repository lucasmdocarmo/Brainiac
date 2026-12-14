**Verify a Rust change:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features`
with warnings denied, and `cargo test --workspace --all-features` (a run of 0 tests checked nothing). The exact
commands are in `.claude/brainiac/rust.md`, "Commands"; this repo's own commands win where it has them.
