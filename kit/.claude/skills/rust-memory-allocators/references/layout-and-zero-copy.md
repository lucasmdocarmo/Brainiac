# Memory layout and zero-copy

Read this when the size or field order of a type matters (cache footprint, false sharing, wire
and file formats), and when bytes should be read as typed data without a copy or an allocation.

Checked on 2026-11-26 against the Rust Reference ("Type layout"), the standard library
documentation for Rust 1.100.0 and the documentation of zerocopy 0.8.66, bytemuck 1.25.2,
rkyv 0.8.18 and bytes 1.12.2. Unless a block says otherwise, each example was built and run on
the Rust Playground (stable 1.100.0, edition 2024, and again on 1.100.1 on 2026-12-07), is clean
under Clippy 0.1.100 and unchanged by rustfmt; the one with `unsafe` was run under Miri with
Stacked Borrows and with Tree Borrows.

## What a representation guarantees

The Reference opens the chapter with the rule that matters most: "Type layout can be changed
with each compilation." Only what is listed here is promised.

| Attribute | Guaranteed | Not guaranteed | Use |
|---|---|---|---|
| none (`repr(Rust)`) | Each field is aligned; fields do not overlap; the type's alignment is at least that of its largest field | Field order, padding, size. "There are no other guarantees" | Everything that stays inside the program |
| `repr(C)` | Fields in declaration order, with C's padding rules; size is a multiple of the alignment | Nothing about the bytes in the padding | FFI, files, shared memory, anything another program reads |
| `repr(transparent)` | Same layout and ABI as its one non-zero-sized field | | Newtypes that must pass where the inner type passes |
| `repr(packed)`, `repr(packed(N))` | Field alignment lowered to at most N (1 by default), so no padding between fields at N = 1 | Field order, unless combined with `C`. Since Rust 1.80 the compiler may reorder the fields of a `repr(packed)` struct | Wire formats, always as `repr(C, packed)` |
| `repr(align(N))` | Alignment raised to at least N (a power of two); size rounded up to a multiple of it | Field order | Keeping a value on its own cache line |
| `repr(u8)`, `repr(u32)`, ... on a field-less enum | The size and alignment of that integer | | Enums that cross FFI or are stored in bytes |

`align` and `packed` cannot be combined on one type.

```rust
use std::mem::offset_of;
use std::num::NonZeroU32;

// The same three fields under four representations.
#[expect(dead_code, reason = "only the layout is inspected")]
struct DefaultOrder {
    side: u8,
    id: u64,
    quantity: u32,
}

#[repr(C)]
struct COrder {
    side: u8,
    id: u64,
    quantity: u32,
}

#[repr(C, packed)]
struct WireOrder {
    side: u8,
    id: u64,
    quantity: u32,
}

/// One per cache line, so that two of them never share a line.
#[repr(align(64))]
struct PerCoreCounter {
    value: u64,
}

// Hot/cold split: the fields the matching loop reads, and the rest behind an index.
struct HotOrder {
    price_ticks: i64,
    quantity: u32,
    cold: u32, // index into a side table of `ColdOrder`
}

#[expect(dead_code, reason = "only the layout is inspected")]
struct ColdOrder {
    client_tag: [u8; 32],
    received_ns: u64,
    text: Option<Box<str>>,
}

// Layout facts the code relies on, checked at compile time on every build.
const _: () = assert!(size_of::<COrder>() == 24);
const _: () = assert!(size_of::<WireOrder>() == 13);
const _: () = assert!(size_of::<HotOrder>() == 16);
const _: () = assert!(align_of::<PerCoreCounter>() == 64);

fn main() {
    // repr(C): declaration order, C padding. u8 + 7 padding, u64, u32 + 4 padding.
    assert_eq!((size_of::<COrder>(), align_of::<COrder>()), (24, 8));
    assert_eq!(
        (
            offset_of!(COrder, side),
            offset_of!(COrder, id),
            offset_of!(COrder, quantity)
        ),
        (0, 8, 16)
    );

    // Default representation: the compiler may reorder fields. Not guaranteed.
    println!(
        "default: size {} align {}",
        size_of::<DefaultOrder>(),
        align_of::<DefaultOrder>()
    );

    // packed: no padding, alignment 1, and fields that may be misaligned.
    assert_eq!((size_of::<WireOrder>(), align_of::<WireOrder>()), (13, 1));
    assert_eq!(offset_of!(WireOrder, id), 1);
    let wire = WireOrder {
        side: 1,
        id: 42,
        quantity: 100,
    };
    // Reading a packed field by value copies it out; that is always fine.
    let id = wire.id;
    // A pointer to it must be read with `read_unaligned`; `&wire.id` does not compile.
    let quantity_ptr = &raw const wire.quantity;
    // SAFETY: `quantity_ptr` points to an initialised `u32` field inside `wire`, which is
    // alive; `read_unaligned` has no alignment requirement.
    let quantity = unsafe { quantity_ptr.read_unaligned() };
    assert_eq!((wire.side, id, quantity), (1, 42, 100));

    // align(64): the size is rounded up to the alignment, so an array has one per line.
    assert_eq!(size_of::<PerCoreCounter>(), 64);
    let counters = [const { PerCoreCounter { value: 0 } }; 4];
    assert_eq!(size_of_val(&counters), 256);
    assert_eq!(counters[3].value, 0);

    // Niches: where a type has an invalid bit pattern, `Option` uses it and costs nothing.
    assert_eq!(size_of::<Option<Box<u64>>>(), size_of::<Box<u64>>());
    assert_eq!(size_of::<Option<&u64>>(), size_of::<&u64>());
    assert_eq!(size_of::<Option<NonZeroU32>>(), 4);
    assert_eq!(size_of::<Option<u32>>(), 8); // no niche: a tag plus padding

    let hot = HotOrder {
        price_ticks: 10_050,
        quantity: 7,
        cold: 0,
    };
    assert_eq!(
        hot.price_ticks * i64::from(hot.quantity) + i64::from(hot.cold),
        70_350
    );
    println!(
        "hot {} bytes, cold {} bytes",
        size_of::<HotOrder>(),
        size_of::<ColdOrder>()
    );
}
```

On Rust 1.100.0 and 1.100.1, x86-64 it prints `default: size 16 align 8` and
`hot 16 bytes, cold 56 bytes`. The default layout placed the three fields in 16 bytes where
`repr(C)` needs 24; that is the compiler using its freedom to reorder, and no version promises
the same result.

### `repr(packed)` and unaligned references

A packed struct can hold a `u64` at an odd address. A reference to it would be a misaligned
reference, which is undefined behaviour to create, so the compiler rejects it:

```rust
// compile_fail: E0793
#[repr(C, packed)]
struct WireOrder {
    side: u8,
    id: u64,
}

fn main() {
    let order = WireOrder { side: 1, id: 42 };
    let id: &u64 = &order.id; // error[E0793]: reference to field of packed struct is unaligned
    println!("{} {id}", order.side);
}
```

What to do instead, in order of preference (the Reference's own list):

1. Copy the field to a local: `let id = order.id;`. In a formatting macro write `{ order.id }`
   with braces, because `println!("{}", order.id)` takes a reference.
2. If a pointer is needed, take it with `&raw const order.id` (Rust 1.82) and read it with
   `read_unaligned`; write with `write_unaligned`.
3. Avoid the problem: use byte-order-aware field types whose alignment is 1 (the `zerocopy`
   example below), so that a plain `repr(C)` struct has no padding and no misaligned field.

A further limit: a packed type cannot contain a type with `repr(align)` (the Reference; since
Rust 1.100 the diagnostic is the deny-by-default lint `aligned_fields_in_packed`).

### Niches

Where a type has bit patterns that are never valid, an enum around it can use one of them as
its tag. The documentation of `Option` guarantees this for a fixed list: `Option<T>` has the
same size and alignment as `T` when `T` is `Box<U>`, `&U`, `&mut U`, a function pointer,
`NonZero*`, `NonNull<U>`, or a `repr(transparent)` wrapper around one of those. For other types
(an `enum` inside an `Option`, `Option<bool>`) the compiler usually does the same, without a
guarantee.

Use it deliberately: an id that is never 0 stored as `NonZeroU32` makes `Option<Id>` four bytes
instead of eight, in every table that holds one.

### Size checks that fail the build

A hot struct that grows by one field can cross a cache line without anyone noticing. Pin the
facts the design depends on:

- `const _: () = assert!(size_of::<HotOrder>() == 16);` at module level fails the build of every
  target the moment the size changes. `size_of` and `align_of` are in the prelude since Rust
  1.80, and `offset_of!` is stable since 1.77.
- For a default-representation type the number can differ between targets and compiler
  versions. Assert an upper bound (`<= 64`), or put the assertion behind `#[cfg(target_...)]`.
- The size of a future is checked the same way at run time: `size_of_val(&future)` in a test.
- Clippy's `large_enum_variant` (group `perf`) reports an enum whose largest variant dwarfs the
  others; box that variant if it is rare.

## Layout for the cache

The unit the processor fetches is a cache line. A scan that needs one field of each element
still pulls whole elements through the cache.

```rust
#![forbid(unsafe_code)]

/// Array of structs: one `Vec`, each element holds every field.
#[derive(Clone, Copy)]
struct Level {
    price_ticks: i64,
    quantity: u32,
    order_count: u32,
    last_update_ns: u64,
}

/// Struct of arrays: one `Vec` per field, the same index in each.
#[derive(Default)]
struct Levels {
    price_ticks: Vec<i64>,
    quantity: Vec<u32>,
    order_count: Vec<u32>,
    last_update_ns: Vec<u64>,
}

impl Levels {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            price_ticks: Vec::with_capacity(capacity),
            quantity: Vec::with_capacity(capacity),
            order_count: Vec::with_capacity(capacity),
            last_update_ns: Vec::with_capacity(capacity),
        }
    }

    fn push(&mut self, level: Level) {
        self.price_ticks.push(level.price_ticks);
        self.quantity.push(level.quantity);
        self.order_count.push(level.order_count);
        self.last_update_ns.push(level.last_update_ns);
    }

    fn len(&self) -> usize {
        self.price_ticks.len()
    }

    /// Reads only the `quantity` column: 4 bytes per level pass through the cache.
    fn total_quantity(&self) -> u64 {
        self.quantity
            .iter()
            .map(|&quantity| u64::from(quantity))
            .sum()
    }

    /// A row view when one whole level is needed.
    fn get(&self, index: usize) -> Option<Level> {
        Some(Level {
            price_ticks: *self.price_ticks.get(index)?,
            quantity: *self.quantity.get(index)?,
            order_count: *self.order_count.get(index)?,
            last_update_ns: *self.last_update_ns.get(index)?,
        })
    }
}

/// Reads `quantity` out of every 24-byte element: the other 20 bytes come along.
fn total_quantity_aos(levels: &[Level]) -> u64 {
    levels.iter().map(|level| u64::from(level.quantity)).sum()
}

fn main() {
    let rows: Vec<Level> = (0..1000_u32)
        .map(|i| Level {
            price_ticks: 10_000 + i64::from(i),
            quantity: i % 7,
            order_count: 1,
            last_update_ns: u64::from(i),
        })
        .collect();

    let mut columns = Levels::with_capacity(rows.len());
    for row in &rows {
        columns.push(*row);
    }

    assert_eq!(columns.len(), rows.len());
    assert_eq!(columns.total_quantity(), total_quantity_aos(&rows));
    let level = columns.get(10).expect("row 10 exists");
    assert_eq!(
        (level.price_ticks, level.order_count, level.last_update_ns),
        (10_010, 1, 10)
    );

    // Bytes that pass through the cache for one scan of `quantity`.
    println!("AoS scan: {} bytes", size_of_val(rows.as_slice()));
    println!(
        "SoA scan: {} bytes",
        size_of_val(columns.quantity.as_slice())
    );
}
```

It prints `AoS scan: 24000 bytes` and `SoA scan: 4000 bytes`: the bytes that have to pass
through the cache to sum 1000 quantities. That ratio is arithmetic; the effect on run time is
not, and has to be measured (`perf stat -e cache-references,cache-misses`, and a benchmark of
the real loop).

- **Struct of arrays** when loops read one or two fields of many elements. It costs one
  allocation per column, a `push` per column, and no `&Level` to hand out. Crates that derive
  the columns exist (`soa_derive` 0.14, last release March 2025; `soa-rs` 1.0); a hand-written
  version like the one above is usually short enough.
- **Array of structs** when each access uses most of the fields of one element.
- **Hot/cold split** when a few fields are read on every pass and the rest rarely: keep the hot
  fields in the dense array and move the rest to a second array at the same index, as
  `HotOrder` and `ColdOrder` do above. A `Box` for the cold part works too and costs an
  allocation per element.
- **False sharing**: two values written by different threads must not share a line.
  `#[repr(align(64))]` on a wrapper does it for 64-byte lines. `crossbeam_utils::CachePadded`
  (0.8) uses 128 bytes on x86-64 and AArch64; its documentation gives the reason, that the
  prefetcher pulls pairs of 64-byte lines. Pad only the few fields that different threads
  write: each padded value occupies its whole alignment. `perf c2c record` and
  `perf c2c report` show the contended lines.
- **Indices instead of pointers**: a `u32` index into a `Vec` is half the size of a pointer on a
  64-bit target and keeps the elements contiguous (`writing-allocators.md`, the slab).

## Bytes as typed data without a copy

Three crates turn `&[u8]` into `&T` safely. They differ in what they check and when.

| Crate | Version, last release | Model | Checks | Byte order | Use it for |
|---|---|---|---|---|---|
| `zerocopy` | 0.8.66, 2026-11-25, MSRV 1.56 | Derived traits state what a type allows: `FromBytes` (any bytes are valid), `TryFromBytes` (validated at run time), `IntoBytes` (no padding), `KnownLayout`, `Immutable`, `Unaligned` | The derives verify the type at compile time; conversions check length and alignment at run time and return `Result` | Explicit types: `zerocopy::byteorder::{U16, U32, U64, ...}` in either order | Network and file headers; any fixed-layout struct in a byte buffer |
| `bytemuck` | 1.25.2, 2026-07-19 | `Pod` ("plain old data"), plus the finer `NoUninit` and `AnyBitPattern`; functions `cast`, `cast_ref`, `cast_slice`, each with a `try_` form | Derives verify the type; casts check size and alignment at run time (the plain forms panic, the `try_` forms return an error) | The machine's own; the documentation reminds that results are "endian dependant" | In-memory reinterpretation: numeric slices, GPU and SIMD buffers, records in a memory map on one architecture |
| `rkyv` | 0.8.18, 2026-08-05, MSRV 1.81 | A serialisation format whose archived form is read in place: `to_bytes`, then `access` returns `&ArchivedT` | `access` validates the buffer (feature `bytecheck`, on by default); `access_unchecked` is `unsafe` and trusts it | Little-endian unless the `big_endian` feature is set | Whole object graphs (strings, vectors, maps) that are written once and read many times |

`zerocopy`:

```rust
#![forbid(unsafe_code)]

// zerocopy 0.8: view bytes as a struct with no copy and no `unsafe` in this crate.
use zerocopy::byteorder::little_endian::{U16, U32, U64};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned};

/// A wire header. Every field is a byte-order-aware integer with alignment 1, so the
/// struct has no padding, any 16 bytes are a valid value, and it can sit at any address.
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct Header {
    sequence: U64,
    length: U32,
    kind: U16,
    flags: U16,
}

const _: () = assert!(size_of::<Header>() == 16);

fn main() {
    // A receive buffer: a header, then the payload. The offset 1 makes it misaligned for
    // a `u64` on purpose.
    let mut datagram = vec![0xFF_u8];
    datagram.extend_from_slice(&7_u64.to_le_bytes());
    datagram.extend_from_slice(&5_u32.to_le_bytes());
    datagram.extend_from_slice(&2_u16.to_le_bytes());
    datagram.extend_from_slice(&0_u16.to_le_bytes());
    datagram.extend_from_slice(b"hello");

    // A reference into the buffer: nothing is copied, and the borrow checker ties the
    // header and the payload to `datagram`.
    let (header, payload) =
        Header::ref_from_prefix(&datagram[1..]).expect("the buffer holds a whole header");
    assert_eq!(header.sequence.get(), 7);
    assert_eq!(header.kind.get(), 2);
    assert_eq!(header.flags.get(), 0);
    assert_eq!(payload.len(), header.length.get() as usize);
    assert_eq!(payload, b"hello");

    // A buffer that is too short is an error, not undefined behaviour.
    assert!(Header::ref_from_bytes(&datagram[..8]).is_err());

    // The other direction: the struct viewed as bytes, ready to write to a socket.
    let reply = Header {
        sequence: U64::new(8),
        length: U32::new(0),
        kind: U16::new(3),
        flags: U16::new(0),
    };
    let bytes: &[u8] = reply.as_bytes();
    assert_eq!(bytes.len(), 16);
    assert_eq!(&bytes[..8], &8_u64.to_le_bytes());
}
```

`bytemuck`:

```rust
#![forbid(unsafe_code)]

// bytemuck 1: casts between plain-data types of the machine's own byte order.
use bytemuck::{Pod, PodCastError, Zeroable};

/// A fixed-size record for a memory-mapped table. `Pod` requires: `repr(C)`, no padding,
/// every bit pattern valid, no pointers, no interior mutability. The derive checks it.
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
struct Quote {
    bid_ticks: i64,
    ask_ticks: i64,
    bid_quantity: u32,
    ask_quantity: u32,
}

fn main() {
    let quotes = [
        Quote {
            bid_ticks: 100,
            ask_ticks: 101,
            bid_quantity: 5,
            ask_quantity: 7,
        },
        Quote {
            bid_ticks: 102,
            ask_ticks: 103,
            bid_quantity: 1,
            ask_quantity: 2,
        },
    ];

    // Typed slice to bytes: always succeeds, because `u8` has alignment 1.
    let bytes: &[u8] = bytemuck::cast_slice(&quotes);
    assert_eq!(bytes.len(), 2 * size_of::<Quote>());

    // Bytes back to the typed slice: checked for length and alignment at run time.
    let view: &[Quote] = bytemuck::try_cast_slice(bytes).expect("aligned and a whole number");
    assert_eq!(view, &quotes);

    // The checks fail with an error instead of producing a misaligned reference.
    assert_eq!(
        bytemuck::try_cast_slice::<u8, Quote>(&bytes[1..]).err(),
        Some(PodCastError::TargetAlignmentGreaterAndInputNotAligned)
    );
    assert_eq!(
        bytemuck::try_cast_slice::<u8, Quote>(&bytes[..23]).err(),
        Some(PodCastError::OutputSliceWouldHaveSlop)
    );

    // From an unaligned position, copy the value out instead of borrowing it.
    let copied: Quote = bytemuck::pod_read_unaligned(&bytes[24..48]);
    assert_eq!(copied, quotes[1]);

    // All-zero bytes are a valid value of a `Zeroable` type.
    assert_eq!(Quote::zeroed().bid_ticks, 0);
}
```

`rkyv`:

```rust
// not compiled: the Rust Playground builds rkyv 0.8.18 without its default features
// (`std`, `alloc`, `bytecheck`), so `to_bytes` and `access` are configured out there. Every
// call below follows the examples in the rkyv 0.8.18 documentation on docs.rs for
// `to_bytes`, `access` and `deserialize`.
// Cargo.toml: rkyv = "0.8"
use rkyv::rancor::Error;
use rkyv::{Archive, Deserialize, Serialize};

#[derive(Archive, Serialize, Deserialize, Debug, PartialEq)]
struct Snapshot {
    symbol: String,
    sequence: u64,
}

fn main() -> Result<(), Error> {
    let snapshot = Snapshot {
        symbol: "EURUSD".to_owned(),
        sequence: 42,
    };

    // Serialising returns an `AlignedVec`: an allocation. Keep it off the hot path.
    let bytes = rkyv::to_bytes::<Error>(&snapshot)?;

    // Validated access: checks the buffer, then returns a reference into it. No `Snapshot`
    // and no `String` is built. This is the call for bytes from a file or the network.
    let archived = rkyv::access::<ArchivedSnapshot, Error>(&bytes)?;
    assert_eq!(archived.symbol, "EURUSD");
    assert_eq!(archived.sequence, 42);

    // Full deserialisation back to the native type allocates, like any other format.
    let back = rkyv::deserialize::<Snapshot, Error>(archived)?;
    assert_eq!(back, snapshot);
    Ok(())
}
```

Rules for all three:

- **Never write the cast by hand.** `&*(bytes.as_ptr() as *const Header)` skips the length check
  and the alignment check, and for a type with invalid bit patterns (`bool`, `char`, an enum, a
  reference) the validity check too. Each of those is undefined behaviour when it fails.
  `std::mem::transmute` between reference types has the same problem.
- **Padding is the trap in the other direction.** Viewing a struct with padding as bytes reads
  uninitialised memory. That is why `IntoBytes` and `Pod` refuse such types: add explicit
  padding fields or reorder until the derive accepts the type.
- **Alignment of the buffer is not yours to assume.** A `Vec<u8>` is aligned for `u8`. Either
  use alignment-1 field types (`zerocopy::byteorder`), or copy out (`read_from_bytes`,
  `pod_read_unaligned`), or keep the data in a buffer aligned for the type (`rkyv` returns an
  `AlignedVec`, 16-byte aligned by default).
- **Decide the byte order in the type**, not at each use. A header declared with
  `little_endian::U32` cannot be read wrongly on a big-endian machine.
- **Validate at the trust boundary.** Bytes from a socket or a file go through the checking
  form (`ref_from_bytes`, `try_cast_slice`, `rkyv::access`). The unchecked forms are for bytes
  the same process produced, and need a `// SAFETY:` comment saying why.
- **rkyv's format options are part of the data.** Endianness, alignment and pointer width are
  Cargo features, and its documentation warns that changing them makes existing data
  unreadable. Pin them explicitly in the binary crate.

Schema-based formats that also read in place, `flatbuffers` and `capnp`, trade the derive on
Rust types for a schema file shared with other languages.

## Sharing buffers instead of copying them: `bytes::Bytes`

`Bytes` is a view (pointer, length) plus a handle to shared storage. From its documentation:

- `clone` does not copy the payload. For shared storage it raises a reference count; for
  `Bytes::from_static` it does nothing.
- `slice`, `split_to` and `split_off` return views into the same storage.
- `Bytes::from(Vec<u8>)` takes over the vector's buffer, and `BytesMut::freeze` converts without
  copying.
- `Bytes::copy_from_slice` does copy; so does `BytesMut::extend_from_slice`.

Costs to state in a review: a clone or drop of shared `Bytes` is an atomic update on a count
that every holder shares; a 20-byte slice of a 64 KiB buffer keeps the 64 KiB alive, so copy
small long-lived pieces out; and calls go through a vtable, which the documentation describes.
Example: `crates.md`.

Kernel-level zero copy (`sendfile`, `splice`, `MSG_ZEROCOPY`, `io_uring` fixed buffers) is a
networking topic and is outside this skill.
