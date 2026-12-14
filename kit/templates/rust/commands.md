cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features      # with warnings denied: see .claude/brainiac/rust.md, "Commands"
cargo test --workspace --all-features                       # "running 0 tests" in every binary is a failure
