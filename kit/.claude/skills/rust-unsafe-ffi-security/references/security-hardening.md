# Security of Rust programs: what memory safety leaves to you

Integer overflow, panics and resource exhaustion as attacks, secrets in memory,
cryptography as a consumer, and the exploit mitigations a Rust binary has or can get.
Checked on 2026-11-30 against the rustc book (exploit mitigations, codegen options), the
Unstable Book, the Cargo book (profiles), the standard library documentation, the release
notes for Rust 1.100.0, and the documentation of `subtle` 2.6.1, `zeroize` 1.9.2, `secrecy`
0.10.3, `rustls` 0.23.46, `aws-lc-rs` 1.19.0, `ring` 0.17.14, `getrandom` 0.4.3, `rand` 0.10.4
and checksec 3.2.0; versions re-checked on 2026-12-07 (`rustls` is now 0.23.48 and
`getrandom` 0.4.4, patch releases; the statements below hold for them). The programs were
run on the Rust Playground (stable 1.100.1, edition 2024; `subtle` 2.6.1, `zeroize` 1.9.1 and
`arbitrary` 1.5.0 there on 2026-11-30, `zeroize` 1.9.2 on 2026-12-07) and are clean under
Clippy and unchanged by rustfmt. Shell commands were checked against the manuals and not executed.

The always-on rules are in `.claude/rules/rust/security.md` (secrets, input at trust
boundaries, arithmetic, `unsafe` and FFI, dependencies, cryptography, logging); this file
explains and extends them. The rustc book introduces its mitigation chapter with the point
that matters here: unsafe Rust, and the C it calls, can have the memory-corruption bugs that
mitigations exist for, and safe abstractions over unsafe code give a false sense of security
when the unsafe code is not reviewed and tested.

## 1. What safe Rust does not prevent

Safe Rust rules out undefined behaviour. It does not rule out:

| Class | How it happens in Rust | Where it is handled |
|---|---|---|
| Logic errors at a boundary | a length or index from input used without a check | section 2, `.claude/rules/rust/security.md` |
| Denial of service | a panic, an abort, unbounded recursion, allocation or work driven by input | section 3 |
| Secret exposure | secrets in `Debug` output, logs, memory left behind, timing | section 4 |
| Weak cryptography | home-made constructions, wrong randomness | section 5 |
| Memory corruption | in `unsafe` code, in dependencies' `unsafe`, in linked C and C++ | sections 6 and 7, the rest of this skill |
| Supply-chain compromise | build scripts and procedural macros run code on the build machine | `references/supply-chain-and-verification.md` |

## 2. Integer overflow

- **The behaviour depends on the build.** The rustc book: overflow checks are on when debug
  assertions are on, and off otherwise; with them off, arithmetic wraps. Cargo's `dev` and
  `test` profiles turn them on, `release` and `bench` off. A length computation that passes
  every test can wrap in production.
- **State the intent in the operation** for every value that input can influence:

| Operation | On overflow | Use for |
|---|---|---|
| `checked_add` (and `sub`, `mul`, `div`, ...) | returns `None` | sizes, offsets and counts from input: turn `None` into an error |
| `strict_add` (Rust 1.91) | always panics, whatever the build | internal invariants where overflow is a bug |
| `saturating_add` | clamps at the bound | counters, metrics, back-off |
| `wrapping_add` | wraps, documented | hashes, sequence numbers, ring indices |
| `overflowing_add` | returns the wrapped value and a flag | arithmetic that must carry |
| `unchecked_add` (`unsafe`, Rust 1.79) | undefined behaviour | only with a proof and a measurement; almost never worth it |

- **Conversions** with `as` truncate or change sign silently; use `try_from` on anything
  that came from outside (`.claude/rules/rust/security.md`).
- **Turning overflow checks on in release** (`overflow-checks = true` in `[profile.release]`)
  makes wrap-around a panic everywhere, at a cost: in a summing loop it prevented
  vectorisation on rustc 1.100.0
  (`.claude/skills/rust-compiler-codegen-build/references/codegen-control.md`). It is a
  repository decision with a measurement, never a side effect (`.claude/rules/rust/performance.md`).

## 3. Panics, aborts and unbounded work as denial of service

Anything an attacker can trigger repeatedly that stops a thread or the process is a
denial-of-service vector. In Rust, the sources are:

- **Panics**: indexing, `unwrap`, `expect`, division by zero, `RefCell` borrowed twice, a
  `strict_*` operation, overflow with checks on (shifts by the bit width or more included),
  and `MIN / -1` or `MIN % -1` on a signed type, which the Reference says panics even
  with overflow checks off. With `panic = "unwind"` a panic can be
  caught at a boundary; with `panic = "abort"` every one ends the process.
- **Aborts that are not panics**: allocation failure (the default `handle_alloc_error`
  prints a message and aborts), and **stack overflow**. Measured on the Playground (Linux,
  rustc 1.100.1): a recursive parser given 50 million `[` bytes inside `catch_unwind` printed
  "has overflowed its stack" and "fatal runtime error: stack overflow, aborting" and died
  with SIGABRT. `catch_unwind` does not help.
- **Unbounded work**: a length field that sizes an allocation, nesting depth, element
  counts, decompression ratios, regular expressions with catastrophic backtracking.

So:

- No panicking operation on a path input reaches (`.claude/rules/rust/error-handling.md`). The
  Clippy restriction lints `indexing_slicing`, `unwrap_used`, `expect_used`, `panic` and
  `arithmetic_side_effects` can enforce it in the modules that parse input.
- Every recursive descent over input has a depth limit, and every collection built from
  input has a count limit, both checked before the work.
- `catch_unwind` at a request or connection boundary turns a missed panic into one failed
  request instead of a dead worker, with the unwind strategy only. It is a backstop, not
  the design.

A parser built that way, with the body of a fuzz target that checks two properties (no
panic on any input; what was encoded parses back to the same encoding). The input generator
is written by hand so that it, too, has a depth bound:

```rust
use arbitrary::{Arbitrary, Unstructured};

/// Limits chosen from the protocol, enforced before any work is done.
const MAX_DEPTH: usize = 32;
const MAX_ITEMS: usize = 1024;

/// A nested message: `[` opens a list, `]` closes it, a digit is a leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Leaf(u8),
    List(Vec<Item>),
}

/// Structured fuzz input. Written by hand to bound the nesting the generator produces,
/// so that the harness itself (recursive `encode`) cannot overflow the stack.
impl<'a> Arbitrary<'a> for Item {
    fn arbitrary(source: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        arbitrary_item(source, 0)
    }
}

fn arbitrary_item(source: &mut Unstructured<'_>, depth: usize) -> arbitrary::Result<Item> {
    if depth >= MAX_DEPTH || source.ratio(1_u8, 2)? {
        return Ok(Item::Leaf(source.int_in_range(0..=9)?));
    }
    let count = source.int_in_range(0..=4_u8)?;
    let children = (0..count)
        .map(|_| arbitrary_item(source, depth + 1))
        .collect::<arbitrary::Result<_>>()?;
    Ok(Item::List(children))
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    TooDeep,
    TooMany,
    Unexpected(usize),
    Truncated,
}

/// Parses without recursion limits from the stack size: hostile nesting gets an
/// error, not a stack overflow (which aborts the process and is not catchable).
pub fn parse(input: &[u8]) -> Result<Item, ParseError> {
    let mut items = 0;
    let (item, used) = parse_at(input, 0, 0, &mut items)?;
    if used == input.len() {
        Ok(item)
    } else {
        Err(ParseError::Unexpected(used))
    }
}

fn parse_at(
    input: &[u8],
    at: usize,
    depth: usize,
    items: &mut usize,
) -> Result<(Item, usize), ParseError> {
    *items += 1;
    if *items > MAX_ITEMS {
        return Err(ParseError::TooMany);
    }
    match input.get(at) {
        Some(&digit @ b'0'..=b'9') => Ok((Item::Leaf(digit - b'0'), at + 1)),
        Some(b'[') => {
            if depth == MAX_DEPTH {
                return Err(ParseError::TooDeep);
            }
            let mut children = Vec::new();
            let mut next = at + 1;
            loop {
                match input.get(next) {
                    Some(b']') => return Ok((Item::List(children), next + 1)),
                    Some(_) => {
                        let (child, used) = parse_at(input, next, depth + 1, items)?;
                        children.push(child);
                        next = used;
                    }
                    None => return Err(ParseError::Truncated),
                }
            }
        }
        Some(_) => Err(ParseError::Unexpected(at)),
        None => Err(ParseError::Truncated),
    }
}

pub fn encode(item: &Item, out: &mut Vec<u8>) {
    match item {
        Item::Leaf(value) => out.push(b'0' + value % 10),
        Item::List(children) => {
            out.push(b'[');
            for child in children {
                encode(child, out);
            }
            out.push(b']');
        }
    }
}

/// The body of a fuzz target: any bytes in, properties checked, never a panic except
/// on a broken property. With cargo-fuzz the same body sits in `fuzz_target!`.
pub fn fuzz_one(data: &[u8]) {
    // Property 1: the parser never panics on arbitrary bytes. An `Err` is a correct answer
    // to bad input, so the result itself is not checked here.
    let _ = parse(data);
    // Property 2: whatever is generated and encoded within the limits parses back to it.
    let mut source = Unstructured::new(data);
    if let Ok(item) = Item::arbitrary(&mut source) {
        let mut encoded = Vec::new();
        encode(&item, &mut encoded);
        if let Ok(parsed) = parse(&encoded) {
            let mut again = Vec::new();
            encode(&parsed, &mut again);
            assert_eq!(again, encoded, "round trip changed the message");
        }
    }
}

fn main() {
    assert_eq!(
        parse(b"[1[2]3]"),
        Ok(Item::List(vec![
            Item::Leaf(1),
            Item::List(vec![Item::Leaf(2)]),
            Item::Leaf(3),
        ]))
    );
    assert_eq!(parse(&[b'['; 100_000]), Err(ParseError::TooDeep));
    assert_eq!(parse(b"[1"), Err(ParseError::Truncated));
    // A few fixed inputs stand in for the fuzzer here; a corpus replays the same way.
    for input in [&b""[..], b"[[[[", b"\x00\x01\x02\x03\xff", b"]]", b"[9]"] {
        fuzz_one(input);
    }
}
```

With cargo-fuzz the same body becomes a target (not compiled here: `libfuzzer-sys` is not on
the Playground; checked against docs.rs `libfuzzer-sys` 0.4.13):

```rust,ignore
#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    my_parser::fuzz_one(data);
});
```

## 4. Secrets in memory

```rust
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

/// A shared secret: compared in constant time, wiped on drop, never printed.
pub struct ApiKey {
    // `Zeroizing` overwrites the bytes when the key is dropped, with writes the
    // optimiser may not remove. Copies made earlier (a reallocation, a temporary) are
    // not covered: build the buffer at its final size and do not clone it.
    bytes: Zeroizing<Vec<u8>>,
}

impl ApiKey {
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
        }
    }

    /// Constant time in the contents for keys of equal length. The length itself is
    /// not hidden: `subtle` compares slices of different lengths as unequal at once.
    #[must_use]
    pub fn matches(&self, presented: &[u8]) -> bool {
        bool::from(self.bytes.as_slice().ct_eq(presented))
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

fn main() {
    let key = ApiKey::new(b"k3y-material-from-the-secret-store".to_vec());
    assert!(key.matches(b"k3y-material-from-the-secret-store"));
    assert!(!key.matches(b"k3y-material-from-the-secret-stor3"));
    assert!(!key.matches(b"short"));
    assert_eq!(format!("{key:?}"), "ApiKey(<redacted>)");
}
```

What the crates promise, from their documentation:

- **`subtle`**: comparisons through a `Choice` type built with bitwise operations and an
  optimisation barrier; best effort, because constant time is a property of the compiled
  code and the hardware. Slices of different lengths compare as unequal immediately, so
  the length is not secret. Its debug assertions branch on secrets; it is meant for release
  builds.
- **`zeroize`**: overwrites with volatile writes and, on supported targets, an
  assembly optimisation barrier, so the compiler cannot remove the zeroing. It cannot reach
  copies made earlier: by moves, by a `Vec` or `String` reallocating, by values spilled to
  the stack. Allocate secret buffers at their final size and do not move them around;
  `Pin` helps keep a value in one place.
- **`secrecy`** (0.10.3): `SecretBox<T>` makes every access explicit through
  `ExposeSecret`, hides the value from `Debug`, does not implement `Serialize` unless asked,
  and zeroises on drop. It does not lock memory (`mlock`) or protect pages.

The rules that remain yours: no secret in `Debug`, `Display` or logs; compare with a
constant-time function; keep secrets out of core dumps and swap where the platform allows
(a deployment decision); never generate key material inside Miri (its README: its random
numbers are not suitable for cryptography).

## 5. Cryptography and randomness as a consumer

- **TLS: `rustls`** (0.23.48). Its default cryptography provider is `aws-lc-rs`; `ring` is
  available through a crate feature, and third-party providers exist. Certificate
  verification is done for you and "cannot be turned off or disabled in the main API"; the
  separate `danger` module exists for special cases and is a review item every time it
  appears.
- **`aws-lc-rs`** (1.19.0): bindings to AWS-LC. A non-FIPS build needs a C/C++ compiler and
  no CMake (its documentation); FIPS builds need CMake and Go. (The rustls documentation
  mentions CMake as an `aws-lc-rs` build dependency; the `aws-lc-rs` documentation, which
  owns the question, says CMake is not required for non-FIPS builds.)
- **`ring`** (0.17.14, released 2025-03-11, the latest release at the time of checking): its
  README describes the project as an experiment, says most of its C and assembly comes from
  BoringSSL, and recommends reviewing every commit. Prefer a maintained provider for new
  code; keep `ring` where a dependency already brings it.
- **Randomness**: `getrandom` (0.4.4) reads the operating system's generator; `rand`'s
  `ThreadRng` (0.10) is documented as a cryptographic generator, seeded from the system
  and reseeded every 64 kB, with no automatic reseed after `fork` or a VM snapshot restore.
  For keys and tokens, take bytes from the OS (`getrandom`) or from the crypto library.
- **No primitive and no protocol of your own** (`.claude/rules/rust/security.md`).

## 6. Exploit mitigations in a Rust binary

The rustc book's table for Linux on x86-64:

| Mitigation | In rustc | On by default | How to check the binary (not executed here) |
|---|---|---|---|
| Position-independent executable (ASLR) | yes | yes | `readelf -h bin`: `Type: DYN` |
| Integer overflow checks | yes | only with debug assertions | the profile; see section 2 |
| Non-executable stack and data | yes | yes | `readelf -lW bin`: `GNU_STACK` with `RW`, no `E` |
| Stack clash protection (stack probes) | yes | yes | probes in the prologue of functions with frames larger than a page |
| Read-only relocations and immediate binding (full RELRO) | yes | yes | `readelf -lW bin` shows `GNU_RELRO`; `readelf -dW bin` shows `BIND_NOW` |
| Heap corruption protection | from the allocator | yes (the system allocator's checks) | depends on the allocator in use |
| Stack smashing protection (canaries) | nightly only, `-Z stack-protector` | no | references to `__stack_chk_fail` |
| Forward-edge CFI | nightly only, `-Z sanitizer=cfi` (`kcfi` for kernels) | no | symbols ending in `.cfi`, `__cfi_init` |
| Backward-edge CFI | nightly only, `-Z sanitizer=shadow-call-stack` (AArch64) or `safestack` | no | |

Stable options that change mitigations: `-C relro-level=off|partial|full` (stable since
Rust 1.79; rustc enables full RELRO by default where the target supports it, and full RELRO
costs some memory and start-up time), and `-C control-flow-guard` for Windows Control Flow
Guard (stable since Rust 1.47, off by default, ignored on other targets). Nightly-only:
`-Z cf-protection` for Intel CET (the Unstable Book notes the standard library does not ship
with CET enabled, so every module must be rebuilt with `-Z build-std`), and
`-Z branch-protection` for AArch64 BTI and pointer authentication (same note).
`-Z stack-protector` has no tracking issue, which the Unstable Book takes to mean it is
likely internal to the compiler.

So a pure-Rust release binary built with stable rustc for Linux has PIE, NX, full RELRO and
stack probes, and no stack canaries and no CFI. `checksec` (3.2.0; `checksec file ./bin`,
`--output json` for CI) reports these columns; expect "No Canary" unless C objects built
with a stack protector are linked in, and no FORTIFY data unless C code calls the fortified
libc functions (FORTIFY is a C library feature, not something rustc emits). Verify the
artifact that ships, not the build file: a linked C object or a different linker can change
the result.

The C and C++ parts of a mixed binary get their own hardening flags through `cc` or the
CMake build; those flags and their costs are covered in the C++ edition of this kit.

## 7. Sandboxing (outline)

Memory safety limits what a bug can do inside the process; a sandbox limits what the
process can do. On Linux, maintained crates exist for each layer: `landlock` (0.4.8, from
the Landlock project) for file-system and network access rules, `seccompiler` (0.5.0, from
rust-vmm) and `libseccomp` (0.4.0) for system-call filters, `caps` (0.5.6) for dropping
capabilities. The order is acquire what the hot path needs, drop privileges, restrict,
then accept input. Running untrusted code in-process through WebAssembly is in
`references/interop-tools.md`.

## 8. What the measures cost on a hot path

| Measure | Cost | Evidence and method |
|---|---|---|
| Explicit `checked_*` on input lengths | a compare and a branch per operation, at the boundary | read the assembly of the hot function; usually outside the inner loop |
| `overflow-checks = true` in release | a branch per arithmetic operation; can block vectorisation | measured in `.claude/skills/rust-compiler-codegen-build/references/codegen-control.md` |
| Constant-time comparison | always reads the whole input | proportional to the length; compare once per message |
| Zeroising on drop | one volatile write per byte when the secret is dropped | keep secrets long-lived, not per message |
| Full RELRO, `BIND_NOW` | start-up only | moves symbol resolution out of the first call on the hot path |
| TLS | the handshake at connection set-up; symmetric work per record | benchmark the provider on the target, then the latency harness |
| `catch_unwind` at a boundary | nothing on the path that does not panic (release notes, Rust 1.44) | |

Report the effect of any security measure on the hot path as a latency distribution (p50
to p99.99 and the maximum), measured as `.claude/rules/rust/hot-path.md` describes; removing a
check needs that measurement and a proof that the result is still correct
(`references/hot-path-and-review.md`).

## 9. Sources

- rustc book: Exploit Mitigations; Codegen options (`overflow-checks`, `relro-level`,
  `control-flow-guard`, `panic`).
- Unstable Book: `sanitizer`, `stack-protector`, `cf-protection`, `branch-protection`.
- Cargo book: Profiles (`overflow-checks` defaults).
- Standard library: integer methods (`strict_add`, `checked_add`, `unchecked_add`),
  `handle_alloc_error`, `catch_unwind`, `std::thread` (stack size).
- docs.rs: `subtle` 2.6.1 (`ConstantTimeEq`), `zeroize` 1.9.2 (`Zeroizing`), `secrecy`
  0.10.3, `rustls` 0.23.46, `aws-lc-rs` 1.19.0, `getrandom` 0.4.3, `rand` 0.10.4
  (`ThreadRng`), `libfuzzer-sys` 0.4.13; `ring` README.
- checksec README and release 3.2.0; Miri README (randomness).
- Release notes 1.44, 1.47, 1.79, 1.91.
