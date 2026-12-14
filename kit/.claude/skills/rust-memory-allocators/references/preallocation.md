# Pre-allocation, buffer reuse and borrowing

Read this when a hot path allocates and the fix is to take the memory earlier, keep it longer or
not own it at all. The order of preference:

1. **Borrow.** Take `&str`, `&[u8]`, `&[T]`; return views into the input.
2. **Reuse.** One buffer owned by the caller, cleared between uses.
3. **Pre-allocate.** Reserve the measured maximum at start-up.
4. **Pool.** A fixed set of buffers or objects handed out and returned.
5. **Inline.** `ArrayVec` or `SmallVec` when a small bound is known.

Every example was built and run on the Rust Playground (stable 1.100.0, edition 2024, and again
on 1.100.1 on 2026-12-07), is clean under Clippy 0.1.100 and unchanged by rustfmt, and the ones
with `unsafe` were run under Miri with Stacked Borrows and with Tree Borrows.

## Capacity: what the standard library promises

From the documentation of `Vec` (Rust 1.100); `String` is a `Vec<u8>` underneath and follows the
same rules:

| Call | Guarantee | Not guaranteed |
|---|---|---|
| `Vec::with_capacity(n)`, `vec![x; n]` | Requests room for exactly `n` elements; `capacity() >= n` | That `capacity() == n`: the allocator may hand back more |
| `push`, `insert` | Never reallocate while `len < capacity`; reallocate when `len == capacity` | The growth factor. The documentation says no particular strategy is promised |
| `reserve(k)` | Afterwards `capacity() >= len + k`; may reserve more "to speculatively avoid frequent reallocations" | How much more |
| `reserve_exact(k)` | Afterwards `capacity() >= len + k`; does not deliberately over-allocate | That the capacity is exactly `len + k`: "capacity can not be relied upon to be precisely minimal" |
| `clear`, `truncate`, `pop`, `drain` | "No effect on the allocated capacity" (`clear`); a `Vec` "will never automatically shrink itself, even if completely empty" | |
| `shrink_to_fit`, `shrink_to(n)` | Capacity stays at least `len` (and `n`) | That all excess is released: "the resulting vector might still have some excess capacity" |
| `into_boxed_slice` | Drops excess capacity like `shrink_to_fit`; no reallocation when `len == capacity` | |
| `try_reserve(k)`, `try_reserve_exact(k)` | Return `Err` instead of aborting when the allocation fails | |

Consequences:

- **`reserve` in a loop is fine; `reserve_exact` in a loop is not.** `reserve(10)` before each
  batch keeps amortised growth. `reserve_exact(10)` before each batch asks for a slightly larger
  buffer every time, so it can reallocate, and copy, on every iteration. Use `reserve_exact`
  once, for a size known up front. The documentation says the same: "Prefer `reserve` if future
  insertions are expected."
- **Emptying keeps the memory.** That is what makes reuse work, and it is also how a buffer that
  once held a huge message keeps a huge allocation for the rest of the process.
- **`HashMap::with_capacity(n)`** holds at least `n` entries without reallocating; `VecDeque`,
  `String`, `BinaryHeap` and `PathBuf` have the same family of methods.

```rust
use std::fmt::Write as _;

struct Tick {
    symbol_id: u32,
    price: u64,
}

/// Allocates on every call: a new `Vec`, and a new `String` per tick.
fn render_allocating(ticks: &[Tick]) -> Vec<String> {
    ticks
        .iter()
        .map(|tick| format!("{}@{}", tick.symbol_id, tick.price))
        .collect()
}

/// Allocates nothing once `line` and `out` are warm: the caller owns both buffers.
fn render_into(ticks: &[Tick], line: &mut String, out: &mut Vec<u8>) {
    out.clear();
    for tick in ticks {
        line.clear();
        write!(line, "{}@{}", tick.symbol_id, tick.price).expect("writing to a String cannot fail");
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
}

fn main() {
    // `with_capacity(n)` asks for exactly n elements; pushing up to n never reallocates.
    let mut ids: Vec<u32> = Vec::with_capacity(1000);
    let buffer = ids.as_ptr();
    ids.extend(0..1000);
    assert_eq!(ids.as_ptr(), buffer);
    assert!(ids.capacity() >= 1000);

    // `reserve` may over-allocate so that repeated calls stay amortised O(1).
    // `reserve_exact` asks for no more than needed. Both guarantee only a lower bound.
    let mut amortised: Vec<u8> = Vec::new();
    let mut exact: Vec<u8> = Vec::new();
    for chunk in 0..100 {
        amortised.reserve(10);
        exact.reserve_exact(10);
        amortised.extend_from_slice(&[chunk; 10]);
        exact.extend_from_slice(&[chunk; 10]);
    }
    assert!(amortised.capacity() >= 1000 && exact.capacity() >= 1000);
    println!(
        "after 100 x 10 bytes: reserve -> capacity {}, reserve_exact -> capacity {}",
        amortised.capacity(),
        exact.capacity()
    );

    // `clear`, `truncate`, `pop` and `drain` keep the capacity. Only `shrink_to_fit`,
    // `shrink_to` and `into_boxed_slice` give memory back.
    let capacity = ids.capacity();
    ids.clear();
    assert_eq!((ids.len(), ids.capacity()), (0, capacity));
    ids.extend(0..10);
    ids.shrink_to(16);
    assert!(ids.capacity() >= 16);

    // A table that never changes size: `Box<[T]>` is a pointer and a length, with no
    // capacity field. The conversion drops any excess capacity first. (The sizes are those
    // of Rust 1.100; the layout of `Vec` is not a documented guarantee.)
    let table: Box<[u32]> = ids.into_boxed_slice();
    assert_eq!(size_of::<Box<[u32]>>(), 2 * size_of::<usize>());
    assert_eq!(size_of::<Vec<u32>>(), 3 * size_of::<usize>());
    assert_eq!(table.len(), 10);

    // `clone_from` may reuse the destination's buffer; `a = b.clone()` cannot.
    let source = vec![7_u8; 512];
    let mut destination: Vec<u8> = Vec::with_capacity(1024);
    let buffer = destination.as_ptr();
    destination.clone_from(&source);
    assert_eq!(destination.as_ptr(), buffer);

    // `mem::take` moves a buffer out and leaves an empty one that owns no memory.
    let batch = std::mem::take(&mut destination);
    assert_eq!((batch.len(), destination.capacity()), (512, 0));

    // The same work, with and without allocation in the loop.
    let ticks = [
        Tick {
            symbol_id: 1,
            price: 100,
        },
        Tick {
            symbol_id: 2,
            price: 250,
        },
    ];
    let rendered = render_allocating(&ticks);
    let (mut line, mut out) = (String::with_capacity(32), Vec::with_capacity(256));
    for _ in 0..3 {
        render_into(&ticks, &mut line, &mut out);
    }
    assert_eq!(
        out,
        format!("{}\n{}\n", rendered[0], rendered[1]).as_bytes()
    );
}
```

On Rust 1.100.0 and 1.100.1 the program prints
`after 100 x 10 bytes: reserve -> capacity 1280, reserve_exact -> capacity 1000`. The first
number is the current growth policy at work and may differ in another version.

More forms that keep a loop free of allocation:

| Instead of | Write | Why |
|---|---|---|
| `let v: Vec<_> = iter.collect();` per iteration | `out.clear(); out.extend(iter);` on a `Vec` declared outside the loop | `clear` keeps the capacity |
| `s = format!(..)` | `s.clear(); write!(s, ..)` | Appends into the existing buffer |
| `a = b.clone()` | `a.clone_from(&b)` | "Avoids reallocation if possible" (`Vec::clone_from`) |
| `x.to_string()` to compare or look up | Compare the borrowed forms; look up with `&str` in a `HashMap<String, V>` | `HashMap::get` accepts any borrowed form of the key |
| `v.remove(0)` in a queue | `VecDeque`, or an index into the `Vec` | `remove(0)` shifts every element |
| Returning `Vec<T>` from a function called per message | Take `&mut Vec<T>` to fill, or return an iterator | The caller owns one buffer for all calls |
| `Vec<Vec<T>>` built per message | One flat `Vec<T>` plus a `Vec<Range<usize>>` of the parts | Two allocations that are reused, not one per part |
| `Box<dyn Trait>` per message | An `enum` of the known types, or a generic parameter | No allocation and no indirect call |
| `String` for a small fixed set of names | An integer id from an interning table built at start-up | Comparison and hashing of an integer; no allocation per message |

## A buffer pool

When buffers must outlive the function that fills them (they are queued, sent to another stage
or held across an `await`), reuse through a `&mut` parameter no longer works. A pool hands out
owned buffers and takes them back on drop:

```rust
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

/// A pool of byte buffers for one thread. Every buffer is allocated in `new`.
pub struct BufferPool {
    free: RefCell<Vec<Vec<u8>>>,
    buffer_capacity: usize,
}

/// A buffer on loan. It goes back to the pool, emptied, when dropped.
pub struct PooledBuffer<'pool> {
    pool: &'pool BufferPool,
    buffer: Vec<u8>,
}

impl BufferPool {
    #[must_use]
    pub fn new(buffers: usize, buffer_capacity: usize) -> Self {
        let free = (0..buffers)
            .map(|_| Vec::with_capacity(buffer_capacity))
            .collect();
        Self {
            free: RefCell::new(free),
            buffer_capacity,
        }
    }

    /// Lends an empty buffer, or `None` when all are out. It never allocates.
    pub fn get(&self) -> Option<PooledBuffer<'_>> {
        let buffer = self.free.borrow_mut().pop()?;
        Some(PooledBuffer { pool: self, buffer })
    }

    #[must_use]
    pub fn available(&self) -> usize {
        self.free.borrow().len()
    }
}

impl Deref for PooledBuffer<'_> {
    type Target = Vec<u8>;

    fn deref(&self) -> &Vec<u8> {
        &self.buffer
    }
}

impl DerefMut for PooledBuffer<'_> {
    fn deref_mut(&mut self) -> &mut Vec<u8> {
        &mut self.buffer
    }
}

impl Drop for PooledBuffer<'_> {
    fn drop(&mut self) {
        let mut buffer = std::mem::take(&mut self.buffer);
        buffer.clear();
        // A buffer that grew beyond its size class would make the pool's footprint depend on
        // the largest message ever seen. Give that memory back and keep the pool uniform.
        buffer.shrink_to(self.pool.buffer_capacity);
        // The free list was created with room for every buffer, so this push cannot grow it.
        self.pool.free.borrow_mut().push(buffer);
    }
}

fn main() {
    let pool = BufferPool::new(2, 4096);

    let mut first = pool.get().expect("two buffers are free");
    first.extend_from_slice(b"request 1");
    let address = first.as_ptr();

    let second = pool.get().expect("one buffer is free");
    assert!(pool.get().is_none()); // exhausted: the caller decides how to push back
    drop(second);

    drop(first);
    assert_eq!(pool.available(), 2);

    // The buffer comes back empty, with its capacity, at the same address.
    let again = pool.get().expect("two buffers are free");
    assert!(again.is_empty());
    assert!(again.capacity() >= 4096);
    assert_eq!(again.as_ptr(), address);
}
```

Design points:

- **Fixed population.** `get` returns `None` when the pool is empty. Allocating a new buffer
  instead would hide an overload until memory runs out; decide what `None` means for the service
  (shed load, apply back-pressure, fail the request).
- **Clear on return, not on loan.** The buffer comes back empty, so nobody can read the previous
  user's bytes by mistake. `clear` on a `Vec<u8>` does not write to the memory; data that must
  not linger needs explicit zeroing (the `zeroize` crate).
- **Bound the size on return.** `shrink_to` gives back the excess of a buffer that grew past its
  class. Without it the pool's footprint follows the largest message ever seen.
- **Threads.** This pool uses `RefCell` and is for one thread. Per-thread pools avoid all
  sharing. For a pool shared by several threads, use a bounded lock-free queue of buffers
  (`crossbeam_queue::ArrayQueue<Vec<u8>>`) or one of the crates in `crates.md`; a `Mutex<Vec<_>>`
  works and puts a lock on the hot path.
- **`bytes::BytesMut`** already behaves like a one-buffer pool for network reads: `split` hands
  out the filled part, and `reserve` reclaims the whole buffer once every handle to earlier
  parts is dropped (`crates.md`).

## Uninitialised memory, done soundly

Zeroing a buffer before overwriting it is work that a hot path may not want. The sound tools:

```rust
use std::io::{self, Read};
use std::mem::MaybeUninit;

/// Appends bytes from `source` to `buffer` without zeroing the buffer first.
///
/// Returns the number of bytes appended. Never reads uninitialised memory: the bytes are
/// written through `MaybeUninit` and the length is raised only over what was written.
fn fill_from(buffer: &mut Vec<u8>, source: &[u8]) -> usize {
    let spare: &mut [MaybeUninit<u8>] = buffer.spare_capacity_mut();
    let count = spare.len().min(source.len());
    for (slot, byte) in spare.iter_mut().zip(source) {
        slot.write(*byte);
    }
    let new_len = buffer.len() + count;
    // SAFETY: `new_len <= capacity` because `count <= spare.len()`, and the `count` bytes at
    // `old_len..new_len` were initialised by the loop above.
    unsafe { buffer.set_len(new_len) };
    count
}

/// The safe way to read into a reused buffer: the buffer is zeroed once, when it is
/// created, and never again.
fn read_into(reader: &mut impl Read, scratch: &mut [u8]) -> io::Result<usize> {
    reader.read(scratch)
}

/// Squares of `0..N`, built in place on the heap without first writing zeros.
fn squares_boxed(len: usize) -> Box<[u64]> {
    let mut values: Box<[MaybeUninit<u64>]> = Box::new_uninit_slice(len);
    for (index, slot) in values.iter_mut().enumerate() {
        slot.write((index as u64) * (index as u64));
    }
    // SAFETY: the loop wrote every element of the slice.
    unsafe { values.assume_init() }
}

fn main() -> io::Result<()> {
    let mut buffer: Vec<u8> = Vec::with_capacity(8);
    assert_eq!(fill_from(&mut buffer, b"abc"), 3);
    assert_eq!(fill_from(&mut buffer, b"defghijk"), 5); // only 5 bytes of capacity were left
    assert_eq!(buffer, b"abcdefgh");

    let mut scratch = [0_u8; 16];
    let mut input: &[u8] = b"payload";
    let count = read_into(&mut input, &mut scratch)?;
    assert_eq!(&scratch[..count], b"payload");

    assert_eq!(&*squares_boxed(5), &[0, 1, 4, 9, 16]);

    // A fixed array on the stack, initialised element by element with no `unsafe`.
    let table: [u32; 8] = std::array::from_fn(|index| 1 << index);
    assert_eq!(table[7], 128);
    Ok(())
}
```

The rules (`MaybeUninit`, `Vec::set_len`, `Read::read`):

- **`Vec::set_len(n)` requires that the elements up to `n` are already initialised**, and that
  `n <= capacity`. Initialise through `spare_capacity_mut()` (Rust 1.60) first, then raise the
  length over exactly what was written.
- **`with_capacity(n)` followed at once by `set_len(n)` is the bug to look for.** It makes a
  `Vec` of uninitialised values and breaks the documented precondition, even when every element
  is written before it is read. Clippy denies it (`uninit_vec`, group `correctness`). Miri did
  not report a run in which each byte was written before being read, so a clean Miri run is not
  evidence that this pattern is acceptable.
- **Never pass uninitialised memory to `Read::read`.** Its documentation says that calling it
  with an uninitialised buffer "is not safe, and can lead to undefined behavior", because an
  implementation is allowed to read the buffer. Zero the buffer once and reuse it. The API for
  reading into uninitialised memory (`Read::read_buf`, feature `read_buf`) is still unstable in
  1.100.
- **`MaybeUninit<T>` is the only way to hold a value that is not initialised.**
  `MaybeUninit::uninit().assume_init()` for an integer, a `bool` or a reference is undefined
  behaviour at once (Clippy `uninit_assumed_init`, denied by default).
- **`Box::new_uninit_slice(n)`** (Rust 1.82) and **`Box::new_zeroed_slice(n)`** (1.92) allocate without
  building the value on the stack first; `vec![0_u8; n]` asks the allocator for zeroed memory
  directly, which is the reason Clippy's `slow_vector_initialization` prefers it.
- **Measure first.** Writing zeros to a buffer that is about to be filled is often too small to
  see in a profile. Use these forms when the profile shows the initialisation, not before
  (`.claude/brainiac/rust.md`, foundation 1).

## Borrowing and `Cow`

The allocation that is never requested costs nothing:

```rust
#![forbid(unsafe_code)]

use smallvec::SmallVec;
use std::borrow::Cow;

/// One field of a `key=value;key=value` message, borrowed from the input.
#[derive(Debug, PartialEq, Eq)]
struct Field<'a> {
    key: &'a str,
    value: &'a str,
}

/// Parses without allocating: the iterator yields views into `message`.
fn fields(message: &str) -> impl Iterator<Item = Field<'_>> {
    message
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| Field { key, value })
}

/// Returns the input unchanged when it is already upper case; allocates only otherwise.
fn normalised_symbol(symbol: &str) -> Cow<'_, str> {
    if symbol.bytes().any(|byte| byte.is_ascii_lowercase()) {
        Cow::Owned(symbol.to_ascii_uppercase())
    } else {
        Cow::Borrowed(symbol)
    }
}

/// Accepts a slice, so the caller chooses the storage: `Vec`, array, `SmallVec` or arena.
fn notional(quantities: &[u32], price: u64) -> u64 {
    quantities
        .iter()
        .map(|&quantity| u64::from(quantity) * price)
        .sum()
}

fn main() {
    let message = "35=D;55=eurusd;38=100";
    let mut seen = 0;
    for field in fields(message) {
        seen += 1;
        if field.key == "55" {
            let symbol = normalised_symbol(field.value);
            assert!(matches!(symbol, Cow::Owned(_)));
            assert_eq!(symbol, "EURUSD");
        }
    }
    assert_eq!(seen, 3);
    assert!(matches!(
        normalised_symbol("EURUSD"),
        Cow::Borrowed("EURUSD")
    ));

    // The same function serves every kind of storage.
    let inline: SmallVec<[u32; 4]> = SmallVec::from_slice(&[10, 20]);
    assert_eq!(notional(&inline, 3), 90);
    assert_eq!(notional(&[10, 20], 3), 90);
    let heap: Vec<u32> = inline.to_vec();
    assert_eq!(notional(&heap, 3), 90);

    // What inline storage costs: the container is as large as its inline buffer, in every
    // struct, array and move it takes part in.
    println!("Vec<u32>:               {} bytes", size_of::<Vec<u32>>());
    println!(
        "SmallVec<[u32; 4]>:     {} bytes",
        size_of::<SmallVec<[u32; 4]>>()
    );
    println!(
        "SmallVec<[u32; 64]>:    {} bytes",
        size_of::<SmallVec<[u32; 64]>>()
    );
    println!(
        "Cow<'_, str>:           {} bytes",
        size_of::<Cow<'_, str>>()
    );
    println!("&str:                   {} bytes", size_of::<&str>());
    assert!(size_of::<SmallVec<[u32; 64]>>() >= 64 * size_of::<u32>());
}
```

Output on Rust 1.100.0 and 1.100.1, x86-64 (sizes of standard types are not guaranteed;
smallvec 1.16.5, and 1.16.6 on 1.100.1, without its `union` feature):

```text
Vec<u32>:               24 bytes
SmallVec<[u32; 4]>:     32 bytes
SmallVec<[u32; 64]>:    272 bytes
Cow<'_, str>:           24 bytes
&str:                   16 bytes
```

- **Parse into views.** `split`, `split_once`, `lines`, `trim` and `strip_prefix` return `&str`
  into the input and allocate nothing. Collecting them into a `Vec` allocates; iterate instead.
- **`Cow<'a, T>` for "usually unchanged".** It borrows on the common path and owns on the rare
  one. The price is a branch at each use and a value as large as the owned form.
- **Slices in signatures.** `&[T]` accepts a `Vec`, an array, a `SmallVec`, an arena slice or
  part of any of them, so storage decisions stay with the caller (`.claude/rules/rust/coding-style.md`).
- **The borrow must not outlive the buffer.** A view into a receive buffer cannot be kept after
  the buffer is reused. When a field must be kept, copy that field (into an arena or an
  `ArrayString`), or share the whole buffer with `bytes::Bytes`.

## `SmallVec` and `ArrayVec`: the trade

Inline storage removes the allocation for small cases and makes the container itself bigger.

- **Size the inline capacity from data**: a histogram of real lengths, taken in production. An
  `N` that covers nearly all cases is the goal; an `N` chosen by feel either spills often (two
  costs instead of one) or wastes space in every instance.
- **Count the instances.** The table above shows 272 bytes for 64 inline `u32`. A million of
  those in a `Vec` is 272 MB of inline space whether or not it is used, and moving one copies
  272 bytes.
- **`SmallVec` does not shrink back by itself** once it has spilled, the same as `Vec`;
  `shrink_to_fit` moves the data back inline when it fits.
- **Prefer `ArrayVec` when the bound is hard.** It has no heap path at all, so there is no
  allocation to find later and the full case is an explicit error (`try_push`).
- **Measure.** The `smallvec` documentation describes the benefit as fewer allocator calls and
  better locality "for workloads that fit within the inline buffer". Whether that holds for a
  given workload is a benchmark question.
