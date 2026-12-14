# Domain 15 — Architecture, Workspaces, API Design

Read this for crate boundaries, dependency direction, error strategy, feature flags,
semver, configuration, and observability structure.

## Crate boundaries

A crate is the unit of compilation, of visibility, and of versioning. Split when one of
those three gives you something:

- **Compilation** — a crate that changes rarely and compiles slowly (generated protobuf,
  a large derive-heavy model layer) is worth isolating so edits elsewhere do not rebuild
  it.
- **Visibility** — `pub(crate)` inside one crate versus a genuinely private module in
  another. A boundary you cannot cross is the only boundary that stays.
- **Versioning** — a crate published separately, or one with a different MSRV or feature
  set.

Do not split for aesthetics. Ten crates with circular-feeling dependencies are worse than
one crate with clear modules, because Cargo forbids dependency cycles and you will end up with a
`common` crate that everything depends on — which is the failure mode, not the fix.

## Dependency direction

```
        +-------------------+
        |      runtime      |   binary: config, tracing, tokio, wiring, shutdown
        +-------------------+
           |            |
           v            v
  +--------------+  +--------------+
  | adapters-*   |  | adapters-*   |   gRPC server, store, cache: implement the ports
  +--------------+  +--------------+
           \            /
            v          v
          +---------------+
          |     ports     |   traits describing what the domain needs from the world
          +---------------+
                  |
                  v
          +---------------+
          |    domain     |   types and rules; depends on nothing, no I/O, no runtime
          +---------------+
```

Everything points inward. The payoff is concrete rather than architectural: the domain
crate has no heavy dependencies to compile, unit-tests without a network or a runtime, and can be
benchmarked directly. Swapping the transport touches one crate. If the domain crate ever
needs `tokio`, the boundary has leaked and the leak is visible in `Cargo.toml`.

## Error strategy

| Layer | Type | Why |
| --- | --- | --- |
| Domain / library | Concrete enum via `thiserror` (2.x), `#[non_exhaustive]` | Callers can match; new variants are not breaking |
| Adapters | Own enum, converting inward errors with `#[from]` | Each layer's error names its own failures |
| Binary | `anyhow::Result` with `.context()` | Nobody matches on these; context is what debugging needs |

```rust
#[derive(Debug, thiserror::Error)]
// Other crates must keep a wildcard arm, so a new variant is not a breaking change.
#[non_exhaustive]
pub enum StoreError {
    // The message is for the user: no internal detail.
    #[error("key not found: {key}")]
    NotFound { key: String },
    // `#[source]` makes `Error::source()` return the I/O error, so the chain is kept
    // (anyhow prints it with `{:#}`).
    #[error("backend unavailable")]
    Unavailable(#[source] std::io::Error),
}
```

Three rules that prevent most error-handling pain: never `unwrap()` outside tests and
initialization (and when it appears at initialization, `expect("why this cannot fail")`
with the reason); add context at each boundary crossing, not at the leaf; and keep error
types small, boxing large payloads so `Result` stays cheap to return. The full rule set
is `.claude/rules/rust/error-handling.md`.

## API design

- **Accept borrowed, return owned** — `fn parse(s: &str) -> Result<Config, Error>`. The
  exception is the hot path, where the caller supplies the output buffer.
- **Accept `impl AsRef<Path>` / `impl Into<String>`** at the surface only where callers
  gain from it (`.claude/rules/rust/coding-style.md`), and immediately narrow to a concrete
  type internally so the generic body, which is compiled once per argument type, stays
  small.
- **Constructors that cannot fail take arguments; ones that can return `Result`.** Avoid
  a two-phase `new()` + `init()` — it creates an invalid state the type system then has
  to guard.
- **Builders for more than three optional parameters**, with `build()` returning `Result`
  when required fields may be missing — or a typestate builder where missing fields are a
  compile error.
- **`#[must_use]`** on anything whose result being ignored is a bug: futures, guards,
  builders, `Result`-like types.
- **`#[non_exhaustive]`** on public enums and structs you expect to extend.
- **Newtypes over primitives** for anything with units or identity semantics.

## Feature flags

Features are additive: enabling one must never remove or change an item, because Cargo
unifies features across the dependency graph and any consumer may enable any of them. So
`--no-default-features` plus each feature individually must all compile, and so must the
full set. The combinatorics are why fewer, coarser features are better than many fine
ones.

```bash
cargo hack check --feature-powerset --no-dev-deps      # checks every combination; catches non-additive features
```

`cargo hack` is the separate `cargo-hack` tool; `--no-dev-deps` rewrites `Cargo.toml`
while it runs and restores it afterwards.

Mutually exclusive features (two backends where enabling both is nonsense) are an
anti-pattern — a consumer's transitive dependency can enable the other one. Use a runtime
selection or separate crates instead; where that is impossible, the Cargo book's advice
is a `compile_error!` under `#[cfg(all(feature = "a", feature = "b"))]`.

## Semver discipline

Changes the Cargo book's SemVer chapter classes as major, in the cases that surprise
people: adding a public field to a struct whose fields are all public, or a private
field to such a struct (neither is breaking once the struct has a private field or is
`#[non_exhaustive]`); adding a variant to a public enum that is not `#[non_exhaustive]`;
adding `#[non_exhaustive]` to an existing type with no private fields; adding a trait
item without a default (one with a default is "possibly breaking"); tightening a
generic bound; and adding or removing a function parameter. `cargo-semver-checks` in CI
catches many of these mechanically; its README lists what it cannot detect.

## Configuration

Layer with a clear precedence and validate once at startup into a typed struct:

```
defaults in code  <  config file  <  environment variables  <  command-line flags
```

Parse into a `Config` struct with `figment` or `config` plus `serde`, validate it into a
`ValidatedConfig` (a distinct type), and pass that around. Downstream code then cannot
encounter an invalid value, because the only constructor for the validated type performs
the checks. Secrets go through a type that redacts in `Debug` (`secrecy::SecretString`
in secrecy 0.10; earlier versions spelled it `Secret<String>`), or a hand-written
`Debug` as in `.claude/rules/rust/security.md`, so an accidental log line cannot leak them.

## Observability structure

```rust
// Cargo.toml: tracing = "0.1", tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
// `skip_all` with explicit `fields`: nothing reaches the span unless it is named here.
#[tracing::instrument(skip_all, fields(order_id = %req.id))]
async fn place_order(store: &Store, req: OrderRequest) -> Result<OrderId, Error> {
    tracing::debug!(symbol = %req.symbol, qty = req.qty, "validating");
    let id = store.insert(&req).await?;
    tracing::info!(order_id = %id, "placed");
    Ok(id)
}
```

`#[instrument]` records every argument it is not told to skip, using `Debug`: with
`skip(store)` alone the whole request would be written to the span (and `OrderRequest`
would have to implement `Debug`). `skip_all` plus explicit `fields` records only what
is named.

The discipline that makes logs useful later: fields, not interpolated messages, so the
data is queryable; one span per unit of work with the identifiers that let you join
across services; log levels chosen by audience (`error` = a human must act, `warn` =
degraded but handled, `info` = business events, `debug` = developer detail); and no
logging inside a hot loop — sample or aggregate and emit periodically, because every
event formats its fields and passes through the subscriber, which may take a lock.

## Workspace hygiene

```toml
[workspace]
members = ["crates/*"]
resolver = "3"                                  # Cargo 1.84+; the default only for an edition 2024 root package, so a virtual workspace sets it

[workspace.dependencies]                        # one place to pin versions for the whole workspace
tokio = { version = "1", features = ["rt-multi-thread", "net", "time", "macros"] }
serde = { version = "1", features = ["derive"] }

[workspace.lints.clippy]
undocumented_unsafe_blocks = "deny"
```

Member crates then write `tokio = { workspace = true }`, and `[lints] workspace = true`
to inherit the lint table (`[workspace.lints]` needs Cargo 1.74 or later; a member
that omits the line gets none of it). One version requirement in one place prevents the
skew that puts two incompatible copies of a runtime or a serde derive in one binary.
Resolver `"3"` adds one thing to `"2"`: dependency versions whose `rust-version` is
newer than the workspace's are avoided when an older compatible one exists. Enable
exactly the features you use — `tokio`'s `full` turns on every feature except
`test-util` and the unstable ones. Audit with `cargo tree -d` for duplicate versions
and `cargo +nightly udeps` (the `cargo-udeps` tool, which needs nightly) for unused
dependencies.
