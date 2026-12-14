# serde and JSON: what deserialising costs, and how to pay less

What a serde-based decoder allocates and why, measured; what serde_json does with readers,
escapes, numbers and nesting; and what the SIMD JSON parsers change. Checked on 2026-11-30
against serde.rs (the serde book: "Deserializer lifetimes", field, container and variant
attributes, enum representations), docs.rs for serde 1.0.229, serde_json 1.0.154,
simd-json 0.19.0 and the sonic-rs 0.5.12 README, and serde_json's `Cargo.toml` at tag
v1.0.154 for the feature descriptions. The example was built and run on the Rust Playground
(stable 1.100.1, edition 2024, serde 1.0.229 and serde_json 1.0.154 there), is clean under
Clippy and rustfmt, and is clean under Miri with Stacked Borrows and with Tree Borrows.
Re-run on 2026-12-07 in all four modes with identical counts. serde_json 1.0.155 to 1.0.157
followed on 2026-12-06 and 07; their release notes (`Number` precision from `Value`,
`Display` buffering, an error message, `RawValue` read from a `Map`, nested `RawValue`) do
not touch the paths measured here, but re-run the program for the version you use.

Binary formats and schema evolution are in `binary-formats-and-evolution.md`. Fixed-layout
wire messages (no serde at all) are in
`.claude/skills/rust-async-io-networking/references/protocols-and-codecs.md`.

## 1. Where the cost comes from

A `Deserialize` impl is driven by the format: the format reads bytes and calls the type's
visitor with values. The costs are therefore of three kinds.

- **Allocation for owned output.** A `String`, `Vec`, `Box` or `HashMap` field allocates when
  it is built. A message with five owned strings costs at least five allocations, whatever
  the format.
- **Copies and checks.** Text formats scan every byte, check UTF-8 for strings, unescape, and
  convert decimal digits to numbers.
- **Buffering inside serde.** Some derive features cannot decide what to build until they
  have seen more of the input, so they first collect the input into an internal buffer.
  The serde documentation warns about one of them: "In performance-critical code, the
  implementation approach used by untagged can be costly" (container attributes page).

The lever serde gives you is the lifetime `'de` on `Deserialize<'de>`: a type may borrow
from the input buffer instead of copying out of it.

- **`&str` and `&[u8]` fields borrow implicitly.** Any other type borrows only with
  `#[serde(borrow)]`, typically `Cow<'a, str>` or a nested borrowing struct.
- **Borrowing needs the input to outlive the value.** `serde_json::from_slice` and `from_str`
  take `&'a [u8]` / `&'a str` and can lend from it. `from_reader` requires `DeserializeOwned`:
  the data passed through a buffer that is gone when the call returns, so nothing can be
  borrowed.
- **A borrowed string must exist verbatim in the input.** serde names three string flavours:
  borrowed (lives as long as `'de`), transient (valid only during the call, used for escapes
  and for buffered readers) and owned. A JSON string with an escape (`\n`, `\"`, `\/`) is
  unescaped into a scratch buffer and arrives transient. A `&str` field then fails; a
  `Cow<str>` field copies it into an owned `String` and borrows all the others.

## 2. Measured: one quote, eight ways

The program counts allocations with a counting global allocator. The numbers are from one run
of the program below in debug and in release (identical), with the crate versions above.
They depend on the input and on serde_json's internals; re-run the program for your
versions rather than quoting them.

| Decode | Allocations | Why |
|---|---|---|
| Owned struct (`String` fields), `from_slice` | 2 | One per `String` |
| Borrowed struct (`&str` fields), `from_slice` | 0 | Fields point into the input |
| Borrowed struct, input with an escape | error | "expected a borrowed string" |
| `Cow<str>` fields, no escapes | 0 | Both borrowed |
| `Cow<str>` fields, one escaped string | 2 | The scratch buffer and the owned `String` |
| Owned struct, `from_reader` over the same bytes | 3 | Strings go through the scratch buffer, then into `String`s |
| Routing fields plus `IgnoredAny` payload | 1 | Skipping a payload that nests containers allocated once; a flat payload, none (separate probe) |
| The same message as `serde_json::Value` | 12 | Every string, array and object is built; `size_of::<Value>()` is 32 bytes |
| Externally / internally tagged / untagged enum | 0 / 1 / 1 | The last two buffer the content first |

Nesting: 127 nested arrays parse into a `Value`; 128 return "recursion limit exceeded"
(serde_json 1.0.154, measured). That limit is a stack-overflow guard; see section 3.

```rust
//! What serde_json allocates, counted: owned, borrowed and `Cow` fields, escapes,
//! `IgnoredAny`, `from_slice` against `from_reader`, a `Value` tree, enum
//! representations, and the nesting limit.
use std::alloc::{GlobalAlloc, Layout, System};
use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::Deserialize;
use serde::de::IgnoredAny;

/// Counts every allocation and reallocation, then forwards to the system allocator.
struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every method forwards to `System` with the arguments it received, so the
// `GlobalAlloc` contract is the system allocator's. The counter has no effect on it.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `alloc`'s contract; it is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was returned by `System` for this `layout` (see `alloc`).
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: the caller upholds `realloc`'s contract; it is passed on unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Runs `f` and returns its result with the number of allocations it made.
fn allocations<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOCATIONS.load(Ordering::Relaxed);
    let out = f();
    (out, ALLOCATIONS.load(Ordering::Relaxed) - before)
}

#[derive(Deserialize)]
struct OwnedQuote {
    symbol: String,
    venue: String,
    bid: i64,
    ask: i64,
}

/// `&str` fields borrow from the input; they cannot hold a string that had escapes.
#[derive(Deserialize)]
struct BorrowedQuote<'a> {
    symbol: &'a str,
    venue: &'a str,
    bid: i64,
    ask: i64,
}

/// `Cow` with `#[serde(borrow)]` borrows when it can and allocates only for escapes.
#[derive(Deserialize)]
struct CowQuote<'a> {
    #[serde(borrow)]
    symbol: Cow<'a, str>,
    #[serde(borrow)]
    venue: Cow<'a, str>,
    bid: i64,
    ask: i64,
}

/// Reads the routing fields and skips the payload without building it.
#[derive(Deserialize)]
struct Envelope<'a> {
    seq: u64,
    kind: &'a str,
    #[serde(rename = "payload")]
    _payload: IgnoredAny,
}

#[derive(Deserialize)]
enum External<'a> {
    #[serde(borrow)]
    Quote(BorrowedQuote<'a>),
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Internal<'a> {
    #[serde(borrow)]
    Quote(BorrowedQuote<'a>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Untagged<'a> {
    #[serde(borrow)]
    Quote(BorrowedQuote<'a>),
}

fn spread(q: &BorrowedQuote<'_>) -> i64 {
    assert!(!q.symbol.is_empty() && !q.venue.is_empty());
    q.ask - q.bid
}

fn main() {
    let plain = br#"{"symbol":"EURUSD","venue":"EBS","bid":108512,"ask":108514}"#;
    // `\/` is a JSON escape for `/`: the decoded symbol is not a substring of the input.
    let escaped = br#"{"symbol":"EUR\/USD","venue":"EBS","bid":108512,"ask":108514}"#;

    let (q, n) = allocations(|| serde_json::from_slice::<OwnedQuote>(plain).unwrap());
    println!(
        "owned, from_slice:        {n} allocations ({} {} {})",
        q.symbol,
        q.venue,
        q.ask - q.bid
    );

    let (q, n) = allocations(|| serde_json::from_slice::<BorrowedQuote>(plain).unwrap());
    println!(
        "borrowed, from_slice:     {n} allocations (spread {})",
        spread(&q)
    );
    assert_eq!(n, 0);

    let err = serde_json::from_slice::<BorrowedQuote>(escaped)
        .err()
        .unwrap();
    println!("borrowed, escaped input:  error: {err}");

    let (q, n) = allocations(|| serde_json::from_slice::<CowQuote>(plain).unwrap());
    let both = matches!(q.symbol, Cow::Borrowed(_)) && matches!(q.venue, Cow::Borrowed(_));
    println!(
        "Cow, plain input:         {n} allocations, both borrowed: {both} ({})",
        q.ask - q.bid
    );
    assert_eq!(n, 0);

    let (q, n) = allocations(|| serde_json::from_slice::<CowQuote>(escaped).unwrap());
    println!(
        "Cow, escaped input:       {n} allocations, symbol owned: {} ({}), venue borrowed: {}",
        matches!(q.symbol, Cow::Owned(_)),
        q.symbol,
        matches!(q.venue, Cow::Borrowed(_))
    );

    let (q, n) = allocations(|| serde_json::from_reader::<_, OwnedQuote>(&plain[..]).unwrap());
    println!("owned, from_reader:       {n} allocations ({})", q.symbol);

    let message = br#"{"seq":7,"kind":"quote","payload":{"levels":[[1,2],[3,4]],"note":"x"}}"#;
    let (e, n) = allocations(|| serde_json::from_slice::<Envelope>(message).unwrap());
    println!(
        "envelope, IgnoredAny:     {n} allocations (seq {}, {})",
        e.seq, e.kind
    );

    let (v, n) = allocations(|| serde_json::from_slice::<serde_json::Value>(message).unwrap());
    println!(
        "same message as Value:    {n} allocations; size_of::<Value>() = {}",
        size_of_val(&v)
    );

    let external = br#"{"Quote":{"symbol":"EURUSD","venue":"EBS","bid":108512,"ask":108514}}"#;
    let internal = br#"{"type":"Quote","symbol":"EURUSD","venue":"EBS","bid":108512,"ask":108514}"#;
    let (External::Quote(a), n_ext) =
        allocations(|| serde_json::from_slice::<External>(external).unwrap());
    let (Internal::Quote(b), n_int) =
        allocations(|| serde_json::from_slice::<Internal>(internal).unwrap());
    let (Untagged::Quote(c), n_unt) =
        allocations(|| serde_json::from_slice::<Untagged>(plain).unwrap());
    assert_eq!(spread(&a) + spread(&b) + spread(&c), 6);
    println!("enum allocations: external {n_ext}, internal {n_int}, untagged {n_unt}");

    for depth in [127, 128, 129] {
        let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        match serde_json::from_str::<serde_json::Value>(&nested) {
            Ok(_) => println!("nesting depth {depth}: ok"),
            Err(e) => println!("nesting depth {depth}: {e}"),
        }
    }
}
```

## 3. serde_json specifics

- **`from_slice` over a buffer you already have.** The `from_reader` documentation says it
  does not buffer its input, so wrap a file in `BufReader`, and that "counter to intuition,
  this function is usually slower than reading a file completely into memory and then
  applying `from_str` or `from_slice` on it". It also expects the stream to end after the
  value: on a persistent socket it does not return. Frame the stream first (a length prefix
  or newline-delimited JSON), then decode each frame with `from_slice`.
- **Several values in one buffer**: `Deserializer::from_slice(buf).into_iter::<T>()` gives a
  `StreamDeserializer`; its documentation requires each value to be self-delimiting (object,
  array, string) or followed by whitespace.
- **Skip what you do not read.** Fields absent from the struct are skipped, not built (unless
  `deny_unknown_fields`). A field you must accept but not inspect can be `IgnoredAny`.
- **Forward without parsing.** `&RawValue` (feature `raw_value`) borrows the exact bytes of a
  sub-document; its documentation recommends it over `Value` when a payload only has to be
  copied to another output, "because it does not require memory allocation".
- **Avoid `Value` on a hot path.** It is a tree of owned nodes: 12 allocations for a
  70-byte message above.
- **Numbers.** By default floats are parsed with "best-effort precision"; the
  `float_roundtrip` feature makes f64 to JSON to f64 exact "at an approximately 2x
  performance cost for parsing floats" (serde_json `Cargo.toml`). `arbitrary_precision`
  keeps the digits of a `Number` exactly. Prices and quantities belong in integers with a
  stated scale, or in a decimal type parsed from the string form; never `f64` in an order
  path.
- **Nesting limit.** The deserializer stops at the limit measured above. The feature
  `unbounded_depth` and `Deserializer::disable_recursion_limit` remove it; the documentation
  then tells you to protect the stack yourself (for example with the `serde_stacker`
  adapter) and to beware recursive `Drop`, `Debug` and `Display` of the result. Keep the
  limit for any input you did not produce.
- **Field order and `preserve_order`.** `Map` is a `BTreeMap` by default; `preserve_order`
  switches it to an insertion-ordered map (it adds the `indexmap` dependency). Neither
  changes what a typed struct costs.

## 4. Enum representations

serde has four (enum representations page): externally tagged (`{"Quote": {...}}`, the
default), internally tagged (`#[serde(tag = "type")]`), adjacently tagged
(`#[serde(tag = "t", content = "c")]`) and untagged.

- **Externally tagged** decodes without buffering (0 allocations above): the tag comes
  first and selects the variant.
- **Internally tagged** must find the tag among the fields, which may come in any order. The
  derived code collects every other field into serde's private `Content` buffer while it
  looks for the tag (`TaggedContentVisitor` in serde 1.0.229's `private/de.rs`), even when
  the tag comes first: 1 allocation above, more for larger messages. If you own the
  format, put the tag first and decode in two steps (a small struct with the tag and a
  `&RawValue` body), or use the external representation.
- **Untagged** tries each variant in order against buffered content and reports no useful
  error when none matches. serde suggests a hand-written `Deserialize` or the
  `serde-untagged` crate where it matters.

## 5. SIMD JSON parsers

Both publish benchmark tables made by their authors on their machines; quote none of them.
Measure with your messages, your CPU and your allocator.

| Crate | Version, licence | What its documentation says | Costs to know |
|---|---|---|---|
| `simd-json` | 0.19.0 (2026-10-27), Apache-2.0 OR MIT, MSRV 1.88 | "Rust port of extremely fast simdjson ... with Serde compatibility". Three APIs: serde (`simd_json::serde::from_slice`), borrowed/owned DOM values, and a tape. Picks AVX2 or SSE4.2 at run time (feature `runtime-detection`, default), NEON on aarch64, `simd128` on wasm; otherwise a fallback "significantly slower" | Takes `&mut [u8]`: "the slice will be rewritten in the process", so you need a mutable copy of the input. The README says it uses "a lot of" `unsafe`, lists the testing behind it, and recommends a non-system allocator. `to_*_with_buffers` variants reuse parser buffers |
| `sonic-rs` | 0.5.12 (2026-11-19), Apache-2.0 | SIMD JSON for x86-64 and aarch64 (other targets fall back and "maybe very slower"); parses directly into structs without an intermediate tape; `LazyValue`, `RawNumber`, field lookup without full parsing | The README asks for `-C target-cpu=native`, which ties the binary to the build machine's CPU (a deployment decision: `.claude/skills/rust-compiler-codegen-build/SKILL.md`). Its `sanitize` feature is for sanitizer builds only |

The two work differently: the sonic-rs README says simd-json first parses into a tape and
then builds the struct from the tape, while sonic-rs parses straight into the struct. Which
is faster for your messages (size, nesting, share of strings and floats) is a measurement,
not a property of either crate.

## 6. Rules for decode paths that matter

1. **No JSON on the critical path if you own both ends.** Use a fixed binary layout or a
   schema format (`binary-formats-and-evolution.md`). Keep JSON at the edges: configuration,
   admin APIs, venues that only speak JSON.
2. **Decode from a buffer you own and reuse**, with `from_slice`, into borrowing types.
   `Cow<'a, str>` for any string that can carry escapes.
3. **Cap the input before you parse it**: a maximum frame size, and the recursion limit left
   on. An unbounded `Vec<u8>` filled from a socket is memory the peer controls.
4. **Decode only what you use**: unknown fields skipped, `IgnoredAny` or `&RawValue` for the
   rest.
5. **Externally tagged enums, or a tag-first two-step decode.** Untagged only where a human
   writes the input.
6. **Integers for money.** A float in a price field is a rounding difference waiting for a
   reconciliation.
7. **Validate into domain types right after decoding** (`TryFrom` into types that cannot
   hold invalid values), so the rest of the code never re-checks.
8. **Prove the allocation count in a test**: the counting allocator above, or the test in
   `.claude/skills/rust-memory-allocators/references/hidden-allocations.md`.

## Sources

- serde.rs: "Understanding deserializer lifetimes", "Field attributes", "Container
  attributes", "Variant attributes", "Enum representations".
- docs.rs serde_json 1.0.154: crate page, `from_reader`, `from_slice`, `Deserializer`
  (`disable_recursion_limit`), `StreamDeserializer`, `value::RawValue`; feature list;
  `Cargo.toml` at tag v1.0.154 (comments on `float_roundtrip`, `arbitrary_precision`,
  `preserve_order`).
- simd-json README (repository `simd-lite/simd-json`) and docs.rs simd-json 0.19.0
  (`serde::from_slice`); sonic-rs README (repository `cloudwego/sonic-rs`).
- crates.io API for versions, dates, licences and MSRVs.
