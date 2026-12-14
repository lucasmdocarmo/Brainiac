# Native check fixtures

Run `make check` from the repository root with the pinned toolchain and locked dependency cache available. CI prepares the toolchain and cache, then invokes this same command.

- `protocol/records.jsonl` holds one complete positive result envelope per line. Each case must round-trip through the typed decoder.
- `protocol/invalid.jsonl` holds syntactically valid JSON with invalid protocol fields, types or versions. The regression test checks each expected error class.
- `protocol/truncated.input` is deliberately incomplete JSON. The CLI test sends these bytes to the actual binary and checks exit 2, empty stdout and a structured error on stderr.
- The storage probe creates each fixture in a fresh private temporary directory and removes it after the writer has exited. Its checkpoints use a parent/child handshake. A timeout fails the check.

Keep fixtures synthetic, small and reproducible. A new negative case should identify which invariant it exercises and the diagnostic expected. Credentialed runs and host isolation experiments have separate entry points.
