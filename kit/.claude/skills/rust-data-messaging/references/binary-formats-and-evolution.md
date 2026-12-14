# Binary formats and schema evolution

Which serialisation format to put between two services, what decoding each one costs, and
which changes to a message each one survives. Checked on 2026-11-30 against: the prost
README and docs.rs prost 0.14.6 and prost-build 0.14.6, the open prost issue #2;
protobuf.dev (proto3 language guide, "Proto Best Practices", the Rust reference and "Rust
Proto Design Decisions"); flatbuffers.dev ("Evolution", the Rust language page) and docs.rs
flatbuffers 25.12.19; capnproto.org (schema language, "Evolving your protocol") and docs.rs
capnp 0.28.3; docs.rs rkyv 0.8.18 and the rkyv FAQ; the bincode 3.0.0 crate source and
RustSec advisory RUSTSEC-2025-0141; the postcard README, docs.rs postcard 1.2.0 and the
postcard wire format page; the Cargo book on pre-release requirements; and the crates.io API
for every version. One program was built and run on the Rust Playground (stable 1.100.1,
serde 1.0.229, serde_json 1.0.154) and is clean under Clippy. The schema formats' crates are
not on the Playground; nothing in this file calls them in code. Re-checked on 2026-12-07:
versions (capnp is now 0.28.4), the RustSec advisory, and the program, which gave the same
output.

For the zero-copy derive crates (`zerocopy`, `bytemuck`, `rkyv`) and `bytes::Bytes`, read
`.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`. For SBE, which
is the usual choice for exchange market data, read
`.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`.

## 1. The formats at a glance

| Format, crate | Version (date) | Reads in place? | Self-describing? | Decoding cost | State |
|---|---|---|---|---|---|
| Protocol Buffers, `prost` | 0.14.6 (2026-11-12), MSRV 1.85 | No: decodes into generated structs | Tagged fields (numbers, not names) | `string` becomes `String`, `bytes` becomes `Vec<u8>` unless configured, `repeated` becomes `Vec`: an allocation per such field | README badge "passively-maintained"; regular releases. Needs `protoc` at build time (since prost-build 0.11) |
| Protocol Buffers, `protobuf` (Google) | 4.36.2-release (2026-09-17) | Accessor views over a C or C++ "kernel" | Tagged | Parsing done by upb or C++ Protobuf | Google's official Rust API; "not a pure Rust implementation" (design decisions page). See below on its version string |
| FlatBuffers, `flatbuffers` | 25.12.19 (2025-12-19) | Yes: accessors read the buffer | Tables carry a vtable of field offsets | A verifier pass over the buffer when using the safe `root` functions; then offset arithmetic per access | Google; code from `flatc --rust` |
| Cap'n Proto, `capnp` | 0.28.4 (2026-12-04), MSRV 1.87 | Yes | Pointers and fixed struct layouts | Bounds and traversal accounting per access | Code from `capnpc` |
| `rkyv` | 0.8.18 (2026-08-05) | Yes (`access` validates first) | No | Validation pass, then direct field reads | Rust only |
| `postcard` | 1.2.0 (2026-11-21); 2.0.0-rc.2 (2026-11-29) | No (serde) | No: "Non Self-Describing Format" | Varint integers; borrowing `&str`/`&[u8]` supported | `#![no_std]` focus; wire format documented and stable since 1.0 |
| `bincode` | 3.0.0 (2025-12-16) | No (serde) | No | | **Do not add.** 3.0.0 is a `compile_error!`; RustSec RUSTSEC-2025-0141 marks it unmaintained and says the team considers 1.3.3 complete |

Choosing:

- **Cross-language, evolving, not the hottest path**: Protocol Buffers with `prost`. The
  allocation per string field is the price; keep such messages off the per-tick path.
- **Cross-language, read in place**: FlatBuffers or Cap'n Proto. You trade construction
  ergonomics (builders, offsets) for decoding without building structs.
- **Exchange market data**: SBE, the venue's own schema (pointer above).
- **Rust on both ends, written once and read many times, schema never changing in place**:
  `rkyv`.
- **Embedded links or compact Rust-to-Rust messages**: `postcard`, with an explicit version
  field (section 3).
- **Fixed-layout records in one process or one machine**: no format at all; `zerocopy` over
  `#[repr(C)]` structs.

### Protocol Buffers in Rust: two different crates

- **`prost`** generates plain structs (README): `string` to `String`, `bytes` to `Vec<u8>`,
  `repeated` to `Vec`, message fields to `Option`, enums to `i32` plus an `enum` type.
  `prost_build::Config::bytes(paths)` generates `bytes::Bytes` instead of `Vec<u8>` for the
  chosen `bytes` fields. Encoding writes into any `BufMut` (`Message::encode`), so a reused
  buffer sized with `encoded_len()` avoids an allocation per message; `encode_to_vec`
  allocates a new one each call.
- **prost drops unknown fields.** Its README lists that it "preserves unknown enum values";
  support for unknown *fields* is prost issue #2, still open. The proto3 guide says Google's
  implementations keep unknown fields and write them back. A relay or proxy built on prost
  that decodes and re-encodes a message silently deletes every field its schema does not
  know. Forward the original bytes instead.
- **`protobuf` 4.x** is Google's Protobuf Rust. Its design page says generated code is
  "backed" by a kernel: C++ Protobuf, C++ Lite, or upb ("the default in open source
  builds"), and that there is no pure Rust kernel. Building it therefore needs a C
  toolchain. Its versions carry a `-release` suffix, which semantic versioning treats as a
  pre-release: crates.io still shows 3.7.2 (the older community `rust-protobuf` line) as the
  newest stable version, and the Cargo book says a requirement such as `"4"` does not match
  a pre-release; the exact version must be named. Follow the "Building Rust Protos" page and
  its `protobuf-example` crate.

### FlatBuffers

- **Verify untrusted buffers.** The Rust page: the safe `root`, `size_prefixed_root`,
  `root_with_opts` and `size_prefixed_root_with_opts` "verify the data first. This has some
  performance cost"; the `_unchecked` variants skip it "and may access arbitrary memory".
  `_unchecked` is for bytes your own process wrote; it needs a `// SAFETY:` argument.
- **Reuse the builder.** `FlatBufferBuilder::reset` "re-uses the FlatBufferBuilder's existing
  heap-allocated `Vec<u8>` internal buffer" (docs.rs 25.12.19); create it with
  `with_capacity`.
- **The documentation is ahead of the release.** flatbuffers.dev describes
  `with_internal_capacity` and related constructors that preallocate the builder's internal
  vectors for allocation-free serialisation. The 25.12.19 crate on crates.io does not have
  them (its builder has `new`, `with_capacity`, `from_vec`, `new_in`). Until a release
  ships them, expect the builder's internal vectors to grow on first use and keep their
  capacity across `reset`; prove it with an allocation-counting test.
- **Sharing**: the Rust page says reading a finished buffer touches no memory outside it and
  is read-only, so several threads may read it without synchronisation; a builder belongs
  to one thread.

### Cap'n Proto

- **Set `ReaderOptions` for untrusted input.** `traversal_limit_in_words` caps how many
  8-byte words a reader may traverse, because a message with aliased pointers can be "small
  on the wire" but "much larger when actually traversed"; `nesting_limit` (default 64)
  guards the stack. Calling the same getter twice counts twice, so read a sub-struct once.

### rkyv

Read `.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md` for the API.
For evolution, its documentation is explicit: archived data can be read later "as long as"
the schema has not changed, the format-control features have not changed, and the writer
used a semver-compatible rkyv. There is no evolution mechanism: a changed type is a new
format. Version the type yourself or keep rkyv for data that is rebuilt rather than
migrated (snapshots, caches).

### bincode

`bincode = "3"` does not build: the 3.0.0 crate's `src/lib.rs` is a single `compile_error!`.
The RustSec advisory (RUSTSEC-2025-0141, January 2026) says development stopped
permanently, that the team considers 1.3.3 complete, and lists `wincode`, `postcard`,
`bitcode` and `rkyv` as alternatives. An existing dependency on 1.3.3 or 2.0.1 still builds;
`cargo-audit` reports the advisory
(`.claude/skills/rust-unsafe-ffi-security/references/supply-chain-and-verification.md`).

## 2. What each format lets you change

| Change | Protobuf | FlatBuffers | Cap'n Proto | serde + JSON | serde + postcard | rkyv |
|---|---|---|---|---|---|---|
| Add a field | Safe: old binaries ignore it | Safe at the end of a table (or anywhere when every field has an `id` attribute) | Safe with a number above all existing ones | Safe for old readers unless they `deny_unknown_fields`; new readers need `#[serde(default)]` or `Option` | Breaks: no names or tags on the wire | New format |
| Remove a field | Safe; put the number (and name) in `reserved` | Not allowed; mark it `deprecated` | Not listed as safe, so assume unsafe; rename it obsolete instead | Breaks old readers that require it | Breaks | New format |
| Rename a field | Safe in the binary format; breaks ProtoJSON and text format, which carry names | Safe (names are not serialised) | Safe while the number stays | Breaks old readers; `#[serde(alias)]` lets new readers accept the old name | Safe (names are not serialised) | New format |
| Reorder fields | Safe (numbers identify fields) | Breaks unless every field has an `id` | Safe while numbers stay | Safe | Breaks | New format |
| Change a type | "Wire-compatible" for some pairs (int32 to int64) and lossy for values that do not fit | "Maybe OK" for same-width types, with care | Not allowed (except listed list-to-struct upgrades) | Depends on the values | Breaks | New format |
| Change a default | Defaults are fixed by type in proto3 | Not OK: absent fields were never written | Not allowed | Old data reads differently | n/a | New format |
| Add an enum value | Safe; unknown values are kept (prost keeps them as the `i32`) | Not covered for enums by the Evolution page (unions: add at the end); test it | Safe with a higher number | Old readers fail unless a `#[serde(other)]` unit variant exists (internally or adjacently tagged enums only) | Breaks old readers | New format |

Sources for the rows: the proto3 guide ("Updating a Message Type" with its wire-safe and
wire-compatible lists, "Reserved Field Numbers", "Default Field Values", "Unknown Fields"),
FlatBuffers "Evolution" (rules and the worked V1 to V2 tables), Cap'n Proto "Evolving your
protocol" (including "Any change not listed above should be assumed NOT to be safe"), the
serde attribute pages, the postcard wire format page, and the rkyv crate documentation
("Compatibility").

Rules that follow, whatever the format:

1. **Never reuse a field number or position.** Reserve it.
2. **New fields are optional, with a default every reader agrees on.**
3. **Deploy readers before writers.** A field must be understood (or safely ignored) by every
   consumer before any producer emits it.
4. **Version positional formats explicitly.** For postcard, bincode-style or hand-written
   layouts, make the first element an enum discriminant or a version number and keep
   decoders for the versions still in flight. A length prefix per message lets a reader skip
   what it cannot decode.
5. **Keep unknown data when you forward.** Pass the original bytes on; do not decode and
   re-encode with a schema that may be older than the producer's (prost, above).
6. **Test compatibility mechanically**: keep sample messages from each released schema
   version in the repository and decode them with the current code in CI.

## 3. serde with JSON: the behaviour, run

```rust
//! Schema evolution with serde and a self-describing format (JSON): which changes an
//! old reader and a new reader survive, and the attributes that make them survivable.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

/// Version 1 of an order event, as an old service still reads it.
#[derive(Deserialize)]
struct OrderV1 {
    id: u64,
    qty: u32,
}

/// The same reader written strictly: any field it does not know is an error.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderV1Strict {
    id: u64,
    qty: u32,
}

/// Version 2 renames a field and adds one.
#[derive(Debug, Serialize, Deserialize)]
struct OrderV2 {
    id: u64,
    // Reads data written under the old name; writes only the new one.
    #[serde(alias = "qty")]
    quantity: u32,
    // Old data has no `tif`: without a default, the new reader would reject it.
    #[serde(default)]
    tif: TimeInForce,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
enum TimeInForce {
    #[default]
    Day,
    Ioc,
}

/// Events from a producer that may be newer than this consumer.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type")]
enum Event {
    New {
        id: u64,
    },
    Cancel {
        id: u64,
    },
    // Any tag this build does not know lands here instead of failing the message.
    #[serde(other)]
    Unknown,
}

fn main() {
    let v2 = OrderV2 {
        id: 2,
        quantity: 50,
        tif: TimeInForce::Ioc,
    };
    let v2_json = serde_json::to_string(&v2).unwrap();
    println!("v2 writes:                  {v2_json}");

    // New reader, old data: `alias` maps the old name, `default` fills the new field.
    let r: OrderV2 = serde_json::from_str(r#"{"id":1,"qty":100}"#).unwrap();
    println!("new reader, old data:       {r:?}");
    assert_eq!(r.tif, TimeInForce::Day);

    // Old reader, new data: the unknown `tif` would be ignored, but the old reader
    // requires `qty`, which v2 no longer writes. A rename breaks old readers.
    let old = serde_json::from_str::<OrderV1>(&v2_json).map(|o| o.qty);
    println!(
        "old reader, renamed field:  {:?}",
        old.map_err(|e| e.to_string())
    );

    // Old reader, a field added and the old ones kept: ignored, so this works.
    let added = r#"{"id":3,"qty":5,"tif":"Ioc"}"#;
    let ok: OrderV1 = serde_json::from_str(added).unwrap();
    println!("old reader, field added:    id {} qty {}", ok.id, ok.qty);

    // The strict reader rejects the same message.
    let strict = serde_json::from_str::<OrderV1Strict>(added).map(|o| (o.id, o.qty));
    println!(
        "strict reader, field added: {:?}",
        strict.map_err(|e| e.to_string())
    );

    // An event type this consumer does not know.
    let e: Event = serde_json::from_str(r#"{"type":"Amend","id":9,"qty":7}"#).unwrap();
    println!("unknown event type:         {e:?}");
    assert_eq!(e, Event::Unknown);
    let known: Event = serde_json::from_str(r#"{"type":"Cancel","id":9}"#).unwrap();
    if let Event::New { id } | Event::Cancel { id } = known {
        println!("known event type:           id {id}");
    }
}
```

What it shows (output of the run):

- `v2 writes: {"id":2,"quantity":50,"tif":"Ioc"}`.
- New reader, old data: `alias` accepts `qty`, `default` fills `tif`: `OrderV2 { id: 1,
  quantity: 100, tif: Day }`.
- Old reader, renamed field: the error "missing field qty". A rename is a breaking change for old
  readers even with `alias` on the new side.
- Old reader, field added: accepted, the new field ignored.
- Strict reader, field added: the error "unknown field tif". `deny_unknown_fields` turns every
  addition into an outage; keep it for configuration files, not for messages between
  services.
- Unknown event type: decoded as `Event::Unknown` instead of failing the whole message.

## 4. Decoding costs on a hot path

- **Read-in-place formats move the cost to access.** A FlatBuffers or Cap'n Proto field
  read is offset arithmetic plus checks; reading the same field in a loop repeats it. Copy
  the fields you use into locals once.
- **Verification is proportional to what is verified.** The safe FlatBuffers roots and
  `rkyv::access` validate the buffer before you read anything. Skipping that is `unsafe` and
  only sound for bytes this process produced or authenticated.
- **prost structs allocate per variable-length field.** Reuse is limited: decode builds new
  values. For the per-message path, prefer fixed layouts; use prost for control and
  reference data.
- **Encoding into a reused buffer** (`encode(&mut buf)` after `buf.clear()`, a reset
  FlatBuffers builder) keeps steady-state encoding free of allocation once capacity has
  grown; measure it with a counting allocator, as in `serde-and-json.md`.

## Sources

- prost README (repository `tokio-rs/prost`), docs.rs prost 0.14.6 (`Message`), prost-build
  0.14.6 (`Config::bytes`); GitHub issue tokio-rs/prost#2 "Add support for unknown fields"
  (open).
- protobuf.dev: "Language Guide (proto 3)", "Proto Best Practices", "Rust Reference",
  "Building Rust Protos", "Rust Proto Design Decisions".
- flatbuffers.dev: "Evolution", "Rust"; docs.rs flatbuffers 25.12.19 (`FlatBufferBuilder`).
- capnproto.org "Schema Language" ("Evolving your protocol"); docs.rs capnp 0.28.3
  (`message::ReaderOptions`).
- docs.rs rkyv 0.8.18 ("Compatibility"); rkyv.org FAQ.
- docs.rs bincode 3.0.0 (crate page and `src/lib.rs`); rustsec.org RUSTSEC-2025-0141.
- postcard README (v2 release-candidate notice, format stability), postcard wire format
  ("Non Self-Describing Format"), docs.rs postcard 1.2.0.
- The Cargo Book, "Specifying Dependencies" (pre-releases).
- serde.rs field, container and variant attribute pages.
