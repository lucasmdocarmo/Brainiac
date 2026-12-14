.PHONY: check check-engine check-kit

# One gate for the whole repository. `make check` passing is what "it works" means here.
check: check-engine check-kit

# The Rust engine: format, lints, build, tests, and the storage crash probe.
check-engine:
	cargo fmt --all -- --check
	cargo clippy --locked --offline --all-targets -- -D warnings
	cargo build --locked --offline --all-targets
	cargo test --locked --offline
	cargo run --locked --offline --example storage_probe

# The kit and the documentation: shell scripts and one Python script, no Rust toolchain needed.
check-kit:
	bash eng/check-kit.sh
	bash eng/test-hooks.sh
	bash eng/test-install.sh
	bash eng/gen-skill-catalog.sh --check
	python3 -I eng/gen-planning-views.py --check
	bash eng/check-docs.sh
