# Engineering standards for the engine

**Who this is for:** anyone, human or coding agent, who changes the Rust code of the engine (`src/`,
`schemas/`, `tests/`, `examples/`).

This document states the rules the engine's own code is held to, shows where each rule is enforced,
and gives the steps that make a change complete. After reading it you can run the gate, read its
output, add a command, a schema or an error code without leaving a hole, and tell an enforced rule
from a convention.

## Terms

| Term | Meaning |
|---|---|
| Gate | The set of commands that must all pass before a change is called done: `make check-engine` |
| Locked build | A build that uses exactly the dependency versions in `Cargo.lock` (`--locked`) |
| Offline build | A build that may not touch the network (`--offline`); dependencies must already be fetched |
| Schema name | The version string a JSON document carries, such as `brainiac-provider-budget/v1` |
| Schema file | The JSON Schema of a document type, stored in `schemas/` |
| Parity test | A test that compares a schema file with the schema the CLI prints |
| Error code | A fixed lowercase string that names one failure, such as `provider_budget_exhausted` |
| Diagnostic | The JSON document the CLI prints on standard error when it refuses an input |
| Fixture | A small input file written by hand for a test or an example |
| Child test | A test marked `#[ignore]` that only runs when another test starts it as a subprocess |

## Why there is one gate

The engine's job is to refuse to call something verified without evidence. Its own code is held to
the same rule: "it works" means the gate passed on this exact tree, not that the change looks right.
One command set, the same on a laptop and in CI, removes the question of which checks were run.

Without a gate these go wrong: a formatting change hides a logic change in a diff; a warning that
points at a real defect is ignored because there are fifty others; a dependency drifts to a version
nobody reviewed; a schema file says one thing and the code accepts another.

## The gate

```bash
make check-engine
```

It runs five commands in order and stops at the first failure (`Makefile`):

| # | Command | What a pass proves | What it does not prove |
|---|---|---|---|
| 1 | `cargo fmt --all -- --check` | Every Rust file is formatted the way the pinned toolchain's rustfmt formats it | Anything about behaviour |
| 2 | `cargo clippy --locked --offline --all-targets -- -D warnings` | No compiler or Clippy warning in the library, the binary, the tests or the examples | That the code is correct |
| 3 | `cargo build --locked --offline --all-targets` | Everything compiles with the locked dependencies and no network | That it runs |
| 4 | `cargo test --locked --offline` | Unit tests, integration tests and documentation tests pass | Anything a test does not exercise; anything about a live provider |
| 5 | `cargo run --locked --offline --example storage_probe` | A write killed at seven points is recovered correctly; corrupt or missing evidence is reported, not trusted | Durability on other filesystems or after power loss |

`make check` runs this and then `make check-kit` (the kit and the documentation, see
[maintaining the repository](../guides/maintain.md)). CI (`.github/workflows/check.yml`) runs
`cargo fetch --locked` and then `make check` on macOS. The engine's sandbox tests need macOS
(`/usr/bin/sandbox-exec`): `tests/m2_checks.rs`, `tests/m2_loop.rs` and `tests/m2_ownership.rs`
compile to nothing elsewhere, and most of the library is built only on Unix (`#[cfg(unix)]` in
`src/lib.rs`).

### Worked example: the gate's summary lines

Run on macOS (arm64) with rustc 1.96.0 on 2026-12-14. Commands 1 to 3 print nothing but Cargo's own
progress when they pass:

```console
$ cargo fmt --all -- --check
$ cargo clippy --locked --offline --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.30s
$ cargo build --locked --offline --all-targets
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.14s
```

`cargo test --locked --offline` prints one `test result` line per test binary: 25 lines. The first,
three from the middle and the last:

```console
$ cargo test --locked --offline
     Running unittests src/lib.rs (target/debug/deps/brainiac_core-ba5d84e5217121c7)
…
test result: ok. 24 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 4.21s
…
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 125.11s
…
test result: ok. 9 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 164.78s
…
test result: ok. 13 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 1.32s
…
   Doc-tests brainiac_core
…
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s
```

Added up over the 25 lines: **200 passed, 0 failed, 9 ignored**. That is 26 unit tests, 172
integration tests and 2 documentation tests. The tests ran for about one minute in total;
`tests/m2_checks.rs`, `tests/m2_loop.rs` and `tests/m2_supervisor.rs` start real compilers and
sandboxed processes and take about half of it (9, 16 and 9 seconds).

```console
$ cargo run --locked --offline --example storage_probe
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.25s
     Running `target/debug/examples/storage_probe`
Embedded SQLite 3.46.0 | WAL | synchronous=FULL | fullfsync=ON
before-intent-commit: Absent, temp=false, blob=false
after-intent-commit: Prepared, temp=false, blob=false
before-rename: Prepared, temp=true, blob=false
after-rename: Prepared, temp=false, blob=true
after-directory-sync: Prepared, temp=false, blob=true
before-result-commit: Prepared, temp=false, blob=true
after-result-commit: EvidenceIntact, temp=false, blob=true
corrupt and missing committed evidence: unavailable
```

Each line names a point where the probe kills its writer, then the state the reader finds
afterwards.

## Toolchain and dependency policy

`rust-toolchain.toml` pins the compiler to `1.96.0` with the `rustfmt` and `clippy` components, so
formatting and lint results are the same for everyone. `Cargo.toml` sets `edition = "2024"` and
`publish = false`. There is no `rustfmt.toml`, no `clippy.toml` and no `[lints]` table: the defaults
of the pinned toolchain apply, and warnings are denied by the gate's command line, not by the
manifest. A plain `cargo build` therefore shows warnings without failing; only the gate fails on
them.

| Dependency | Used for | Where |
|---|---|---|
| `serde`, `serde_json` (with `raw_value`) | Every JSON document | throughout |
| `schemars` | Generating JSON Schemas from the Rust types | `src/local_commands.rs` and the types |
| `sha2` | Digests | throughout |
| `rusqlite` (bundled SQLite) | The journal and the budget ledger | `src/journal.rs` |
| `git2` (no default features) | Reading a target repository's state | `src/discovery.rs`, `src/snapshot.rs`, `src/supervisor/completion.rs` |
| `toml` (parse only) | Reading Cargo manifests of target projects | `src/checks.rs`, `src/discovery.rs` |
| `tempfile` | Private temporary files | `src/artifact_store.rs`, `src/snapshot.rs` |
| `rustix` (Unix), `libc` (macOS) | File descriptors, ownership checks, process groups, signals | `src/bounded_fs.rs`, `src/executor.rs` and others |
| `reqwest` (rustls, webpki roots, hickory DNS; no default features), `tokio` | The provider HTTPS client | `src/provider/direct/` |
| `rcgen`, `rustls` (development only) | A local TLS server for tests | `src/provider/direct/tests.rs` |

Rules:

1. **`Cargo.lock` is committed and every gate command uses `--locked`.** A dependency version
   changes only in a change whose purpose is that update. `Cargo.lock` holds 219 packages today.
2. **The gate is offline.** Dependencies are fetched once (`cargo fetch --locked`); nothing in the
   gate may need the network.
3. **Features are named, not inherited.** `reqwest`, `git2`, `toml` and `rustls` set
   `default-features = false`.
4. **No second runtime.** The engine has no JavaScript, TypeScript or Python dependency and uses no
   provider SDK. The provider adapters are written against the HTTP APIs
   ([model providers](providers.md)).
5. **A new dependency needs a reason in the change** and an entry in
   [THIRD-PARTY-NOTICES.md](../../THIRD-PARTY-NOTICES.md) if its licence requires one. This rule is
   a convention: no script checks it.

## Rules for the code

Each rule names where it is enforced. "Convention" means no tool checks it; a reviewer does.

| Rule | Enforced by |
|---|---|
| A fallible function returns a fixed error code: `Result<T, &'static str>` (`src/artifact_store.rs:10`), or a `Diagnostic` with a code and a location | Convention; tests assert the codes |
| An error code never contains a path, a file's content, a URL or a secret | Convention; tests such as `egress_cli_checks_only_configuration_and_never_echoes_invalid_input` |
| Input is bounded before it is parsed: a size limit, then a nesting limit of 32 (`protocol::check_depth`), then strict decoding | Tests with oversized and deeply nested inputs |
| Input types refuse unknown fields (`#[serde(deny_unknown_fields)]`, 122 uses in `src/`) | Tests with extra fields |
| A value that grants authority or holds a secret cannot be built from JSON, copied or printed (for example `provider::security::Credential`, `context::Scope`) | Two `compile_fail` documentation tests and the type definitions |
| `unsafe` is used only for process-group and signal calls in `src/executor.rs`, each with a `SAFETY:` comment | Convention |
| A lint is fixed, not silenced. The three `#[allow(clippy::too_many_arguments)]` in `src/` are the only suppressions | Clippy with `-D warnings` |
| Intent is written to the journal before an effect; the result after it. An unknown outcome blocks, it is never retried blindly | Crash tests in `src/journal.rs`, `src/patch.rs`, `tests/support/supervisor_crash.rs` |
| A command validates all its arguments before it changes anything (`src/local_commands.rs:172`) | Tests that pass incomplete arguments |

### Exit codes

The whole CLI uses four exit codes (`src/main.rs`):

| Code | Meaning | Output |
|---|---|---|
| 0 | The command ran and the result is positive | The result on standard output |
| 1 | An input or output stream failed: the result could not be written, `protocol check` could not read standard input, or `blueprint validate` could not read its file. (`evidence record` reports unreadable standard input as the refusal `evidence_read_failed`, exit code 2.) | Whatever could be written |
| 2 | The input was refused: bad arguments, an invalid document, a policy refusal | A diagnostic on standard error; nothing on standard output |
| 3 | The command ran and its result is valid, but the outcome is negative: a failed check, a failed provider stream, a workflow that is not ready, a completion that is not verified | The result on standard output |

Code 3 exists so a caller can tell "you asked wrongly" (2) from "you asked correctly and the answer
is no" (3). Which results map to 3 is one expression at `src/main.rs:51`.

A refusal has one of three shapes, depending on which part of the CLI produced it:

```console
$ brainiac --json patch apply --root x
{"error":"invalid_arguments","schema":"brainiac-diagnostic/v1"}
$ brainiac --json --help --version
{"schema":"brainiac-cli/v1","error":"invalid_arguments"}
$ brainiac --help --version
Invalid arguments. Run brainiac --help.
```

All three exit with code 2. The first shape comes from a known command group with wrong flags. The
second and third come from the top level: conflicting options here, and also any first word the CLI
does not know. `blueprint validate` and `inspect` print a fourth shape, an object with `error` and
no `schema` field. New commands use the first shape, `brainiac-diagnostic/v1`.

## Schema versioning

1. **Every document type has a schema name** of the form `brainiac-<topic>/v<N>`. Input documents
   carry it in `apiVersion`; results and frames carry it in `schema`. The code has 78 such names;
   all are `v1`.
2. **A version is matched exactly.** A document with another version is refused, for example
   `unsupported_reasoning_request`. There is no "v1 or later" and no silent upgrade.
3. **Unknown fields are refused,** so adding a field to an input type is a change readers and
   writers must both make.
4. **The schema file is generated, never written by hand.** `schemas/<topic>-v<N>.json` is the exact
   output of the matching schema command:

   ```bash
   brainiac provider http-schema > schemas/provider-http-v1.json
   ```

5. **A parity test compares the two.** 24 of the 27 files in `schemas/` have one. Three do not:
   `provider-route-v1.json`, `provider-budget-v1.json` and `context-selection-v1.json`. They match
   the CLI output today (checked by hand for this document), but no test would catch a drift.
6. **A change that makes an existing valid document invalid, or changes its meaning, needs a new
   version:** a new name `…/v2`, a new file `…-v2.json`, and the `v1` name keeps its meaning. No
   `v2` exists yet, so this procedure has never been exercised.
7. **A command's output, its exit code and its error codes are contracts too.** Tests assert them
   and other programs rely on them. Change one only when that is the task.

## Test conventions

| Kind | Where | Count | Notes |
|---|---|---|---|
| Unit tests | `#[cfg(test)]` modules in `src/help.rs`, `src/kit.rs`, `src/toolchain.rs`, `src/journal.rs`, `src/patch.rs`, `src/supervisor/completion.rs`, `src/provider/direct/tests.rs`; `src/supervisor.rs` includes `tests/support/supervisor_crash.rs` | 26 run, 4 ignored | Need private access or a crash inside the library |
| Integration tests | `tests/*.rs`, 22 files | 172 run, 5 ignored | Named by milestone: `foundation`, `protocol`, `m1_*`, `m2_*`, `m3_*`; `daily_cli` covers the daily commands. Most run the real binary (`CARGO_BIN_EXE_brainiac`) |
| Documentation tests | `src/protocol/mod.rs`, `src/provider/security.rs` | 2 | Both are `compile_fail`: they prove a misuse does not compile |
| Shared helpers | `tests/support/*.rs` | none | Included with `#[path]`; not test binaries |
| Fixtures | `tests/fixtures/` (protocol and Blueprint inputs), `examples/` (inputs the documentation also uses) | none | Synthetic, small, reproducible. A fixture is never a recording of a real account |

Rules: a test asserts the exact error code, not only "it failed". A negative case says which
invariant it exercises. A test that needs a process to die uses a real subprocess, not a mock. Tests
use dummy credentials and local sockets; no test opens a connection outside the machine. A failing
check is never replaced by a mock that passes, and a test is never weakened to make a change pass.

**A fixture shaped like a credential is assembled, never written in one piece.** Several tests
need text that looks like an AWS key id, a GitHub token, an API key or a private-key header,
because they prove the engine refuses it. Secret scanners (GitHub's among them) match text and
cannot tell such a fixture from a leak, so the test writes
`concat!("AKIA", "IOSFODNN7EXAMPLE")` instead of the whole string. The compiled test is the same.
`no_file_carries_a_key_shaped_string_in_one_piece` in `tests/foundation.rs` reads every file of
the repository and fails, with the file and the line, when one carries such a string whole.

### The nine ignored tests

They are not disabled tests. Each is the *child half* of a test that needs a second process: one
that is killed mid-write, holds a lock, or starts with a poisoned environment. Rust's test harness
has no "helper process" concept, so the child is an `#[ignore]` test and the parent starts the same
test binary with `--ignored --exact <name>` and the environment the child expects.

| Ignored test | File | Started by | Why a second process |
|---|---|---|---|
| `journal::tests::crash_child` | `src/journal.rs` | `crash_recovery_matrix` | Killed at chosen points while writing the journal |
| `patch::tests::patch_crash_child` | `src/patch.rs` | `interrupted_patch_keeps_intent_and_requires_explicit_boundary_reconciliation` | Killed while applying a patch |
| `supervisor::tests::child` | `tests/support/supervisor_crash.rs` | the supervisor crash tests | Killed while a workflow step is in flight |
| `provider::direct::tests::environment_child` | `src/provider/direct/tests.rs` | `ignores_environment_proxies_and_credentials_in_separate_process` | Runs with proxy and API-key variables set, to prove they are ignored |
| `command_child` | `tests/m1_actions.rs` | the command executor tests | The process the executor runs, limits and cancels |
| `lease_child` | `tests/m1_control.rs` | `separate_processes_cannot_claim_or_clean_active_workspace` | A second owner competing for a workspace |
| `tree_child` | `tests/m2_loop.rs` | the cancellation tests | A process tree that must be killed as a group |
| `credential_parent` | `tests/m3_security.rs` | `provider_credentials_do_not_reach_native_children_or_evidence` | Starts with key variables in its environment |
| `credential_child` | `tests/m3_security.rs` | `credential_parent` | The sandboxed process that must not see the key |

To run one, run its parent:

```console
$ cargo test --locked --offline --lib journal::tests::crash_recovery_matrix
…
test journal::tests::crash_recovery_matrix ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 20 filtered out; finished in 0.90s
```

Running a child directly, or the whole suite with `-- --ignored`, fails: the child reads an
environment variable only its parent sets.

```console
$ cargo test --locked --offline --lib -- --ignored --exact journal::tests::crash_child
…
thread 'journal::tests::crash_child' (127533953) panicked at src/journal.rs:894:60:
called `Option::unwrap()` on a `None` value
…
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 20 filtered out; finished in 0.00s
```

## Making a change complete

A change is complete when the code, the schema, the tests, the documentation and the command list
agree.

### Add a CLI command

1. Write a failing integration test in the `tests/` file of the feature's milestone that runs the
   binary and asserts the output, the exit code and at least one refusal.
2. Add the command's forms, each with one sentence on what it does, to `ENTRIES` in `src/help.rs`
   (and its word to the overview list there), and the command name to the `"commands"` array of
   the `--json` listing in `src/lib.rs`. A test fails when a listed command has no help entry.
   `brainiac --json` lists 88 names today; `eng/check-docs.sh`
   reads that array to check every command shown in the documentation.
3. Add the command's exact flag set to the `expected` table in `src/local_commands.rs`, and the
   handler below it. Flags are `--name value` pairs; a missing, repeated or extra flag is
   `invalid_arguments`.
4. If the result can be negative, give it a `schema` name and add its condition to the exit-code
   expression in `src/main.rs` so that it exits with code 3.
5. Add an input file under `examples/` if the command reads a document.
6. Document the command in the engine document for its topic and in the command table of
   [the engine index](README.md), with output you really produced.
7. Run `make check`.

### Add or change a schema

1. Change the Rust type. Keep `deny_unknown_fields` and `rename_all = "camelCase"`; derive
   `schemars::JsonSchema`.
2. Decide whether existing valid documents stay valid. If not, it is a new version (rule 6 above).
3. Add a schema command if the type has none, then regenerate the file from the CLI.
4. Add or extend the parity test, and update the fixtures under `examples/` and `tests/fixtures/`.
5. Update the document that describes the type. Run `make check`.

### Add an error code

1. Choose a lowercase `snake_case` name that says what was wrong, not where in the code. Search
   `src/` first: reuse an existing code when the cause is the same.
2. Return it before any effect, and put no variable data in it.
3. Add a test that triggers it and asserts the exact string and exit code 2.
4. Add it to the "What can go wrong" table of the document for that topic, with what the reader
   should do.
5. If the code is a new *class* of refusal in the action protocol, it also belongs in the typed enum
   (`protocol::ErrorCode`, `authority::Refusal`) and in that type's schema.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| `cargo fmt --all -- --check` prints a diff and fails | A file is not formatted | Run `cargo fmt --all`, review the diff |
| Clippy reports an `error:` for what is normally a warning | `-D warnings` turns every warning in any target into an error, tests and examples included | Fix the cause. Add `#[allow]` only with a comment that says why |
| Cargo fails and its message names `--locked` | `Cargo.toml` changed without `Cargo.lock` | Update the lock file in the same change, on purpose |
| Cargo fails and its message names `--offline` | A dependency is not in the local cache | Run `cargo fetch --locked` once, with network |
| A sandbox test fails with a start or permission error | The gate is running inside another sandbox, or not on macOS | Run on macOS outside an outer sandbox |
| A parity test fails | A type changed and its schema file did not | Regenerate the file; check the version rule |
| An ignored test fails when run by name | It is a child test | Run its parent |
| `rustc` is not 1.96.0 | `rustup` is not honouring `rust-toolchain.toml` | Install the pinned toolchain with its two components |

## What is not enforced or not built

- Three schema files have no parity test (listed above).
- The dependency rules, the error-code rules and the `unsafe` rule are conventions; no script checks
  them.
- There is no licence or advisory scan of dependencies in the gate.
- No coverage measurement is taken; "tested" means a named test asserts it.
- The gate runs on macOS only. Other platforms are not qualified. Wider CI and evaluation suites are
  Planned, not built: BRC-062.
- Nothing in the gate contacts a model provider. Live qualification is Planned, not built: BRC-035.

**Read next:** [the engine index](README.md) · [model providers](providers.md) · [maintaining the repository](../guides/maintain.md)
