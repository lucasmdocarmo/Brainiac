# Domain 2 — Traits, Generics, Type-System Design

Read this for any API design question, dispatch cost question, or "should this be a
generic or a trait object" decision.

## Dispatch: the actual cost

| | Static (`impl Trait` / `T: Trait`) | Dynamic (`dyn Trait`) |
| --- | --- | --- |
| Call cost | Direct call, often inlined | Load the method pointer from the vtable, then an indirect call |
| Inlining | Possible — the optimizer sees the body | Not through the vtable call, unless the optimizer can prove the concrete type; constant folding stops at the call |
| Code size | One copy per instantiation; drives compile time and I-cache pressure | One copy total |
| Compile time | Grows with instantiation count | Flat |
| Object layout | Value inline | Wide pointer: data ptr + vtable ptr (16 bytes on a 64-bit target) |

What can be put in figures, with its source: a call through `dyn` allocates nothing
(counted, `memory-and-allocation.md`); the method pointer is one more load (4 cycles
at best from L1 on Skylake Client: Intel Optimization Reference Manual, 248966-051US,
table 2-16); and when the CPU predicts the wrong target, the cost is a branch
misprediction, 15 to 20 clock cycles on Intel Haswell to Skylake and 15 to 25 on AMD
Zen 5 (Agner Fog, "The microarchitecture of Intel, AMD, and VIA CPUs", edition of
2026-05-23). A loop that always calls the same implementation is predicted well; one
that alternates between implementations is not. No source gives a figure for the lost
inlining, because it depends on what the callee is. Measure it: one criterion
benchmark with the generic form and one with `&dyn`, the same input through
`std::hint::black_box` (`performance-tuning.md`), `perf stat -e branches,branch-misses`
for the misprediction rate, and `cargo asm` to see whether the call was inlined.

The honest rule: the indirect call itself is rarely the bottleneck; **lost inlining**
is. A `dyn` call inside a loop stops the loop from being optimized as a whole (for
example vectorized). So the question is never "how expensive is the vtable" but "what
optimization does the opaque boundary prevent." Put `dyn` at coarse boundaries
(plugins, adapters, one call per request) and generics in inner loops, and measure
before converting one into the other (`.claude/rules/rust/performance.md`).

Monomorphization has a real cost the other way: a generic function instantiated 40
times is 40 copies in the binary and 40 units of optimizer work. Diagnose with
`cargo llvm-lines` and `cargo bloat`. The standard fix is the **thin generic
wrapper**: a small generic public function that immediately calls a non-generic inner
function taking `&dyn` or concrete types.

```rust
use std::io::{self, Write};

// The generic function is only a shim: each `W` instantiates one call, and the body is
// compiled once, behind `&mut dyn Write`.
pub fn write_all<W: Write>(w: &mut W, data: &[u8]) -> io::Result<()> {
    write_all_inner(w as &mut dyn Write, data)
}

fn write_all_inner(w: &mut dyn Write, data: &[u8]) -> io::Result<()> {
    w.write_all(data)
}
```

## Object safety (now "dyn compatibility")

The Rust Reference and the compiler's diagnostics (E0038) now say "dyn compatible";
"object safe" is the former name for the same rules.

A trait is usable as `dyn Trait` only if every method is either dispatchable or
opted out with `where Self: Sized`. A dispatchable method has no type parameters
(lifetime parameters are fine), uses `Self` only in the receiver, and is not an
`async fn` and does not return `impl Trait`. The trait itself must not have `Sized`
as a supertrait, must have no associated constants, and no generic associated types.
Escape hatches: mark non-dispatchable methods `where Self: Sized`, or split the trait
into a dyn-compatible core and an extension trait with a blanket impl.

```rust
// The dyn-compatible core: no generic methods, and `Self` only as the receiver.
pub trait Encoder {
    fn encode(&self, out: &mut Vec<u8>);
}

// Conveniences go in an extension trait, where they cannot break the rules that keep
// `Encoder` dyn compatible.
pub trait EncoderExt: Encoder {
    fn to_vec(&self) -> Vec<u8> {
        let mut v = Vec::new();
        self.encode(&mut v);
        v
    }
}

// `?Sized` makes the blanket impl cover `dyn Encoder` as well.
impl<T: Encoder + ?Sized> EncoderExt for T {}
```

## Associated types vs generic parameters

- **Associated type** when there is exactly one sensible choice per implementing type
  (`Iterator::Item`, `Deref::Target`). It removes a parameter from every downstream
  signature and lets inference flow.
- **Generic parameter** when a type may implement the trait several ways
  (`From<T>`, `AsRef<T>`). Each impl is a distinct instantiation.

Getting this wrong is the most common cause of "my trait is unusable" — a generic
parameter that should have been associated forces every caller to annotate.

## Coherence and the orphan rule

You may implement a trait for a type only if the trait or the type is local to your
crate. (With generics the exact rule is: the trait is local, or at least one of the
types in the impl is local and no uncovered type parameter appears before it; see
"Orphan rules" in the Rust Reference.) This prevents two crates from defining
conflicting behavior for the same pair. The workaround is the
**newtype**:

```rust
// A local type: the orphan rule now allows implementing foreign traits for it.
pub struct Millis(pub u64);

impl std::fmt::Display for Millis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}ms", self.0)
    }
}
```

Newtypes are also the primary defense against primitive obsession. `fn place(px: u64,
qty: u64)` invites an argument swap that compiles; `fn place(px: Price, qty: Qty)`
does not. With `#[repr(transparent)]` the wrapper is guaranteed the same layout and
ABI as its field.

## GATs — generic associated types

Stable since Rust 1.65. They let an associated type carry its own parameters, which is what
lending iterators and zero-copy parsers need:

```rust
pub trait LendingIterator {
    // The item borrows from the iterator, so its type needs a lifetime parameter.
    type Item<'a>
    where
        Self: 'a;

    // Each item is valid only until the next call.
    fn next(&mut self) -> Option<Self::Item<'_>>;
}
```

This is how you hand out a view into a reused buffer without allocating per item —
the pattern for a packet decoder or a log reader on a hot path.
The cost is that `LendingIterator` cannot use the `Iterator` adapter ecosystem, and a
trait with a generic associated type is not dyn compatible; weigh that before
choosing it.

## Sealed traits

Prevents downstream impls while still exporting the trait, so you can add methods
without a breaking change:

```rust
// `Sealed` is public inside a private module: other crates can see that `Codec`
// requires it, and cannot name it to implement it.
mod private {
    pub trait Sealed {}
}

pub trait Codec: private::Sealed {
    // No implementation exists outside this crate, so adding a method here breaks nobody.
    fn id(&self) -> u8;
}
```

## Typestate

Encode a protocol in types so misuse fails at compile time and the runtime check
disappears:

```
Connection<Disconnected> --connect()--> Connection<Connected> --auth()--> Connection<Ready>
                                                                              |
                                                              only Ready has fn send()
```

Each transition consumes `self` by value and returns the next state. The marker types
are zero-sized, so the whole state machine costs nothing at runtime — the state lives
only in the type. Use `PhantomData<fn() -> S>` for the marker: it does not claim to
own an `S`, and it is `Send + Sync` whatever `S` is.

## Const generics

`struct Ring<const N: usize>` gives compile-time-sized buffers with no heap, and lets
the optimizer see `N` for bounds-check elimination and unrolling. With a power-of-two
`N`, write the index wrap as `& (N - 1)`. The limits on stable Rust 1.100: a const
parameter's type is an integer type, `bool` or `char`; arithmetic on a const
parameter in a type (`[T; N * 2]`) is rejected ("generic parameters may not be used
in const operations"; the nightly feature is `generic_const_exprs`), so design around
a single parameter.

## Zero-sized types

`()`, empty structs, `PhantomData` occupy zero bytes and vanish in codegen. Uses:
typestate markers, unit-struct traits for dispatch, `HashSet<K>` as `HashMap<K, ()>`,
capability tokens proving a check was performed. A `Vec<()>` of length n allocates
nothing.

## Niche optimization

The compiler packs enum discriminants into unused bit patterns of the payload. The
standard library guarantees it for a fixed list: `Option<&T>`, `Option<&mut T>`,
`Option<Box<T>>`, `Option<NonNull<T>>`, `Option<fn(...)>` and `Option<NonZero*>` have
the same size and alignment as the payload (`std::option`, "Representation"). Other
niche uses are an optimization the compiler performs but does not promise.
Consequences worth designing around:

- `Option<NonZeroU32>` is 4 bytes (guaranteed); `Option<u32>` is 8 with rustc 1.100.
  In a struct-of-many, that halves the bytes moved.
- `Result<(), Box<dyn Error>>` is the size of `Box<dyn Error>` itself: two pointers,
  because a box of a trait object is a wide pointer. The `Ok(())` case costs no extra
  space (`std::result`, "Representation").
- Custom niches: `NonZeroUsize` for indices where 0 is invalid, so `Option<Index>`
  stays one word.

```
Option<u32>                   Option<NonZeroU32>
+------+---------+            +---------+
| tag  | payload |            | payload |     tag is encoded as the value 0
+------+---------+            +---------+
   4   +    4  = 8 bytes           4 bytes
```

## Error type design

- Library crates: a concrete error enum with `thiserror`, `#[non_exhaustive]` so
  adding variants is not a breaking change, and `#[source]` chaining.
- Binaries: `anyhow::Result` with `.context(...)` at each layer boundary.
- Never `Box<dyn Error>` in a library's public API — it erases the ability to match.
- Keep error types small. A `Result<T, E>` is at least as large as `E`, so a 200-byte
  `E` makes every such `Result` at least 200 bytes, on the success path too; box the
  payload (`Box<ErrorRepr>`) when the error is large and rare.
  `size_of::<Result<T, E>>()` in a test is a cheap regression guard.

`.claude/rules/rust/error-handling.md` holds the kit's rules for error types; they agree
with this list.
