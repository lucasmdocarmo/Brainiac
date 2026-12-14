# Wire protocols and codecs: fixed layouts, framing, FIX, SBE, Aeron, ITCH

How to turn bytes from a socket into values without copying more than needed, without
allocating, and without undefined behaviour; and which crates exist for the financial
protocols. Checked on 2026-11-27 against docs.rs for zerocopy 0.8.66, bytemuck 1.25.2,
nom 8.0.0 and winnow 1.0.5; Nasdaq's TotalView-ITCH 5.0 and MoldUDP64 specifications; the
FIX 4.4 field definitions and QuickFIX's checksum code; the SBE reference implementation's
README; and the crates.io API and repositories for every crate named. Three complete programs
were built and run on the Rust Playground (stable 1.100.0; zerocopy 0.8.63, nom 8.0.0,
winnow 1.0.5 there) and are clean under Clippy. All three are `#![forbid(unsafe_code)]`.
Crate versions and repository dates re-checked, and the programs run again on stable
1.100.1 (zerocopy 0.8.66, nom 8.0.0, winnow 1.0.5 there), on 2026-12-07.

## 1. Rules for decoding

1. **Check the length once, then use fixed offsets.** `<&[u8; N]>::try_from(slice)`,
   `first_chunk::<N>()` and `split_first_chunk::<N>()` turn a slice into an array reference
   or `None`; after that the compiler knows every index is in range.
2. **Never trust a length or count from the wire.** `get(..n)`, `split_at_checked(n)`. An
   index expression with a wire value is a panic that a remote party controls.
3. **Byte order is part of the field's type.** `u32::from_be_bytes`, or a type such as
   `zerocopy::byteorder::big_endian::U32` whose only accessor converts. A plain `u32` field
   in a wire struct is correct on one architecture family and wrong on the other.
4. **No pointer casts to `#[repr(C)]` structs.** `&*(bytes.as_ptr() as *const Header)` is
   undefined behaviour when the address is not aligned for `Header`, and also when some bit
   pattern is invalid for a field (`bool`, an enum, a reference). Use explicit reads or a
   crate that proves the cast (section 2).
5. **`#[repr(C, packed)]` is not the easy way out.** Taking a reference to a field of a
   packed struct is a compile error (E0793) because the reference would be misaligned; every
   access has to copy the field out.
6. **Validate enumerated bytes when decoding**, into a Rust `enum`. After that the rest of
   the program cannot hold an invalid side or message type.
7. **Prices and quantities stay integers** with the scale the specification states. A float
   introduced in the decoder is a rounding error introduced for the whole system.
8. **Borrow from the receive buffer.** The decoded form holds `&[u8]` for text fields; copy
   only what outlives the buffer.
9. **Dispatch with `match` on the message type**, which compiles to a jump table or a
   comparison chain, not through `Box<dyn Handler>` per message.

## 2. A fixed-layout message

The message is Nasdaq TotalView-ITCH 5.0 "Add Order - No MPID Attribution": 36 bytes, every
integer big-endian, the timestamp a 48-bit count of nanoseconds since midnight, the price a
32-bit integer with four implied decimals (offsets from the specification: type 0, stock
locate 1, tracking number 3, timestamp 5, order reference 11, side 19, shares 20, stock 24,
price 32).

```rust
//! Decoding a fixed-layout big-endian message two ways: a zero-copy view with
//! `zerocopy`, and explicit field reads with the standard library only.
//! The message is Nasdaq TotalView-ITCH 5.0 "Add Order - No MPID Attribution" (36 bytes).
#![forbid(unsafe_code)]

use zerocopy::byteorder::big_endian::{U16, U32, U64};
use zerocopy::{FromBytes, Immutable, KnownLayout, Unaligned};

/// The wire layout. Every field type has alignment 1 and states its byte order, so
/// the struct has no padding and can be laid over any 36 bytes.
#[derive(FromBytes, KnownLayout, Immutable, Unaligned)]
#[repr(C)]
struct AddOrderWire {
    message_type: u8,
    stock_locate: U16,
    tracking_number: U16,
    /// Nanoseconds since midnight, 48 bits.
    timestamp: [u8; 6],
    order_reference: U64,
    side: u8,
    shares: U32,
    /// Right-padded with spaces.
    stock: [u8; 8],
    /// Fixed point with four implied decimals.
    price: U32,
}

const _: () = assert!(size_of::<AddOrderWire>() == 36);
const _: () = assert!(align_of::<AddOrderWire>() == 1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Buy,
    Sell,
}

/// The decoded form the rest of the program uses: native integers, a checked side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AddOrder {
    stock_locate: u16,
    tracking_number: u16,
    timestamp_nanos: u64,
    order_reference: u64,
    side: Side,
    shares: u32,
    stock: [u8; 8],
    /// Price in units of 0.0001: an integer, never a float.
    price_e4: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeError {
    WrongLength,
    WrongType,
    BadSide,
}

fn side_from(byte: u8) -> Result<Side, DecodeError> {
    match byte {
        b'B' => Ok(Side::Buy),
        b'S' => Ok(Side::Sell),
        _ => Err(DecodeError::BadSide),
    }
}

fn u48_from_be(bytes: [u8; 6]) -> u64 {
    let mut wide = [0_u8; 8];
    wide[2..].copy_from_slice(&bytes);
    u64::from_be_bytes(wide)
}

/// Zero-copy: checks the length, then reads fields through a reference into the datagram.
fn decode_view(message: &[u8]) -> Result<AddOrder, DecodeError> {
    let wire = AddOrderWire::ref_from_bytes(message).map_err(|_| DecodeError::WrongLength)?;
    if wire.message_type != b'A' {
        return Err(DecodeError::WrongType);
    }
    Ok(AddOrder {
        stock_locate: wire.stock_locate.get(),
        tracking_number: wire.tracking_number.get(),
        timestamp_nanos: u48_from_be(wire.timestamp),
        order_reference: wire.order_reference.get(),
        side: side_from(wire.side)?,
        shares: wire.shares.get(),
        stock: wire.stock,
        price_e4: wire.price.get(),
    })
}

/// No dependency: one length check, then constant offsets that the compiler can see.
fn decode_manual(message: &[u8]) -> Result<AddOrder, DecodeError> {
    let bytes: &[u8; 36] = message.try_into().map_err(|_| DecodeError::WrongLength)?;
    if bytes[0] != b'A' {
        return Err(DecodeError::WrongType);
    }
    // `first_chunk` on a sub-slice of a fixed array cannot fail here; the pattern
    // keeps every read free of panicking index arithmetic.
    let field = |offset: usize| &bytes[offset..];
    Ok(AddOrder {
        stock_locate: u16::from_be_bytes(*field(1).first_chunk().expect("in range")),
        tracking_number: u16::from_be_bytes(*field(3).first_chunk().expect("in range")),
        timestamp_nanos: u48_from_be(*field(5).first_chunk().expect("in range")),
        order_reference: u64::from_be_bytes(*field(11).first_chunk().expect("in range")),
        side: side_from(bytes[19])?,
        shares: u32::from_be_bytes(*field(20).first_chunk().expect("in range")),
        stock: *field(24).first_chunk().expect("in range"),
        price_e4: u32::from_be_bytes(*field(32).first_chunk().expect("in range")),
    })
}

fn main() {
    // Locate 7, tracking 2, 09:30:00.000000001, reference 1_000_001, buy 300 "MSFT" at 412.3400.
    let nanos: u64 = (9 * 3600 + 30 * 60) * 1_000_000_000 + 1;
    let mut sample = [0_u8; 36];
    sample[0] = b'A';
    sample[1..3].copy_from_slice(&7_u16.to_be_bytes());
    sample[3..5].copy_from_slice(&2_u16.to_be_bytes());
    sample[5..11].copy_from_slice(&nanos.to_be_bytes()[2..]);
    sample[11..19].copy_from_slice(&1_000_001_u64.to_be_bytes());
    sample[19] = b'B';
    sample[20..24].copy_from_slice(&300_u32.to_be_bytes());
    sample[24..32].copy_from_slice(b"MSFT    ");
    sample[32..36].copy_from_slice(&4_123_400_u32.to_be_bytes());

    let expected = AddOrder {
        stock_locate: 7,
        tracking_number: 2,
        timestamp_nanos: nanos,
        order_reference: 1_000_001,
        side: Side::Buy,
        shares: 300,
        stock: *b"MSFT    ",
        price_e4: 4_123_400,
    };
    assert_eq!(decode_view(&sample), Ok(expected));
    assert_eq!(decode_manual(&sample), Ok(expected));

    // The view works at any address: the struct has alignment 1.
    let mut shifted = [0_u8; 37];
    shifted[1..].copy_from_slice(&sample);
    assert_eq!(decode_view(&shifted[1..]), Ok(expected));

    assert_eq!(decode_view(&sample[..35]), Err(DecodeError::WrongLength));
    assert_eq!(decode_manual(&sample[..35]), Err(DecodeError::WrongLength));
    sample[19] = b'X';
    assert_eq!(decode_view(&sample), Err(DecodeError::BadSide));
    sample[0] = b'F';
    assert_eq!(decode_manual(&sample), Err(DecodeError::WrongType));
    println!("{expected:?}");
}
```
**zerocopy** (0.8.66, minimum Rust 1.56) proves at compile time that a cast between bytes and
a type is sound. The derives do the checking:

| Trait | The derive checks that | Needed for |
|---|---|---|
| `FromBytes` | Every bit pattern is a valid value of the type | Bytes to type |
| `IntoBytes` | The type has no padding and no uninitialised bytes | Type to bytes |
| `KnownLayout` | zerocopy can reason about the type's layout | The reference conversions |
| `Immutable` | No interior mutability | Shared-reference conversions |
| `Unaligned` | The alignment is 1 | A view at any address |
| `TryFromBytes` | Validity can be checked at run time | Types with invalid bit patterns: `bool`, field-less enums |

- `ref_from_bytes` checks size and alignment and returns a reference into the buffer;
  `ref_from_prefix` returns the reference and the rest, for a header followed by a body;
  `read_from_bytes` copies into a value and has no alignment requirement.
- Because every field above is a byte, a byte array or an unaligned integer wrapper, the
  struct has alignment 1 and the view works at any offset of a datagram. With native `u32`
  fields `ref_from_bytes` would fail on a misaligned buffer, which is the correct answer.
- The derives need the crate's `derive` feature.

**bytemuck** (1.25.2) offers the same idea with a smaller surface: `Pod` and `Zeroable`
marker traits, `try_from_bytes` (fails on wrong size or alignment) and `pod_read_unaligned`
(copies). It has no byte-order wrappers of its own, so wire structs are built from byte
arrays or combined with explicit conversion.

**View or explicit reads?** For a 36-byte message both compile to a handful of loads and
byte swaps; choose by maintenance. The view states the layout once and keeps offsets out of
the code. The explicit form has no dependency and nothing to audit. Look at the generated
code for the hot message types before believing either is faster (`cargo asm`, or Compiler
Explorer with the same rustc and flags).

## 3. Framing on a byte stream

TCP delivers bytes, not messages. A reader keeps a buffer, appends what `read` returns, takes
complete frames from the front and keeps the unfinished tail. The frame here is the shape
SoupBinTCP uses: a two-byte big-endian length, then a type byte and the payload.

```rust
//! Length-prefixed framing on a byte stream, three ways: by hand, with `nom` 8 and
//! with `winnow` 1.0. The frame is a two-byte big-endian length, then one type byte
//! and the payload (the shape SoupBinTCP uses). All three borrow from the input.
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame<'a> {
    kind: u8,
    payload: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step<'a> {
    /// A frame, and the number of input bytes it used.
    Frame(Frame<'a>, usize),
    /// The input ends inside a frame: read more.
    Incomplete,
    /// The stream is corrupt: a length of zero has no type byte.
    Invalid,
}

fn by_hand(input: &[u8]) -> Step<'_> {
    let Some((length, rest)) = input.split_first_chunk::<2>() else {
        return Step::Incomplete;
    };
    let length = usize::from(u16::from_be_bytes(*length));
    let Some(body) = rest.get(..length) else {
        return Step::Incomplete;
    };
    match body.split_first() {
        Some((&kind, payload)) => Step::Frame(Frame { kind, payload }, 2 + length),
        None => Step::Invalid,
    }
}

fn with_nom(input: &[u8]) -> Step<'_> {
    use nom::Parser;
    use nom::combinator::rest;
    use nom::multi::length_data;
    use nom::number::complete::be_u8;
    use nom::number::streaming::be_u16;

    // A `streaming` parser reports `Err::Incomplete` when the input ends too early.
    // The body, once complete, is parsed with `complete` parsers: running out is an error.
    let body = length_data(be_u16::<&[u8], nom::error::Error<&[u8]>>);
    let mut frame = body.and_then((be_u8, rest));
    match frame.parse(input) {
        Ok((rest, (kind, payload))) => {
            Step::Frame(Frame { kind, payload }, input.len() - rest.len())
        }
        Err(nom::Err::Incomplete(_)) => Step::Incomplete,
        Err(_) => Step::Invalid,
    }
}

fn with_winnow(input: &[u8]) -> Step<'_> {
    use winnow::Parser;
    use winnow::binary::{be_u8, be_u16, length_take};
    use winnow::error::{ContextError, ErrMode};
    use winnow::stream::Partial;
    use winnow::token::rest;

    // `Partial` marks the input as possibly unfinished: running out is `Incomplete`.
    let mut stream = Partial::new(input);
    let body: Result<&[u8], ErrMode<ContextError>> = length_take(be_u16).parse_next(&mut stream);
    let body = match body {
        Ok(body) => body,
        Err(ErrMode::Incomplete(_)) => return Step::Incomplete,
        Err(_) => return Step::Invalid,
    };
    // The body is complete, so it is parsed as a whole slice.
    let mut body_input = body;
    let parsed: Result<(u8, &[u8]), ErrMode<ContextError>> =
        (be_u8, rest).parse_next(&mut body_input);
    match parsed {
        Ok((kind, payload)) => Step::Frame(Frame { kind, payload }, 2 + body.len()),
        Err(_) => Step::Invalid,
    }
}

type ParseFn = for<'a> fn(&'a [u8]) -> Step<'a>;

/// Feeds a stream to a parser in pieces, as a socket would deliver it, with one
/// fixed buffer and a compaction when a partial frame is left at the end.
fn reassemble(stream: &[u8], piece: usize, parse: ParseFn) -> Vec<(u8, Vec<u8>)> {
    let mut buffer = [0_u8; 64];
    let mut filled = 0;
    let mut frames = Vec::new();
    for chunk in stream.chunks(piece) {
        buffer[filled..filled + chunk.len()].copy_from_slice(chunk);
        filled += chunk.len();
        let mut start = 0;
        loop {
            match parse(&buffer[start..filled]) {
                Step::Frame(frame, used) => {
                    frames.push((frame.kind, frame.payload.to_vec()));
                    start += used;
                }
                Step::Incomplete => break,
                Step::Invalid => panic!("corrupt test stream"),
            }
        }
        // Move the unfinished tail to the front: at most one partial frame.
        buffer.copy_within(start..filled, 0);
        filled -= start;
    }
    assert_eq!(filled, 0);
    frames
}

fn main() {
    // Three frames: 'S' with five bytes, 'H' with none, 'U' with three.
    let stream = b"\x00\x06Shello\x00\x01H\x00\x04Uabc";
    let expected = vec![
        (b'S', b"hello".to_vec()),
        (b'H', Vec::new()),
        (b'U', b"abc".to_vec()),
    ];
    let parsers: [(&str, ParseFn); 3] = [
        ("by hand", by_hand),
        ("nom", with_nom),
        ("winnow", with_winnow),
    ];
    for (name, parse) in parsers {
        // Every split of the stream gives the same frames.
        for piece in 1..=stream.len() {
            assert_eq!(
                reassemble(stream, piece, parse),
                expected,
                "{name}, {piece}"
            );
        }
        assert_eq!(parse(b"\x00\x00"), Step::Invalid, "{name}");
        assert_eq!(parse(b"\x00"), Step::Incomplete, "{name}");
    }
    println!(
        "three parsers agree on every split of {} bytes",
        stream.len()
    );
}
```
- **The parser returns three outcomes**: a frame and its length, "incomplete", or "invalid".
  Treating "incomplete" as an error drops connections on every split read; treating
  "invalid" as "incomplete" waits for ever on a corrupt stream.
- **One fixed buffer per connection**, sized for the largest legal frame plus one read.
  A frame larger than the buffer is a protocol error, not a reason to grow.
- **Compaction is a `copy_within` of the partial tail**, at most one frame. A ring buffer
  avoids it at the price of frames that wrap.
- **`read` in a loop, never `read_exact` in a `select!` branch**
  (`references/tokio-runtime.md`, section 7).
- **`tokio_util::codec`** (`Decoder`, `Framed`, `LengthDelimitedCodec`) packages this pattern
  over `bytes::BytesMut`. It is the right default for services. What `BytesMut` and `Bytes`
  allocate and share is in
  `.claude/skills/rust-memory-allocators/references/layout-and-zero-copy.md`.

Parser combinators:

| Crate | Version | Notes |
|---|---|---|
| `nom` | 8.0.0 (2025-01-26), MSRV 1.65 | Byte-oriented, zero-copy. Each parser exists in a `complete` and a `streaming` module; the streaming ones return `Err::Incomplete` when the input ends early. In version 8 combinators are values with a `parse` method (`Parser` trait), and a tuple of parsers is a sequence |
| `winnow` | 1.0.5 (2026-11-05), MSRV 1.65 | A parser combinator library with a different input model from nom: parsers take `&mut input` and advance it; wrapping the input in `Partial` turns running out of input into `ErrMode::Incomplete`. `binary::length_take`, `be_u16` and the like cover binary formats |

For a fixed binary layout neither is needed: the hand-written version is seven lines. They
pay off for formats with alternatives, repetition and optional parts (FIX repeating groups,
text protocols, configuration).

## 4. FIX tag=value

The classic encoding: fields `tag=value` separated by SOH (0x01). From the FIX 4.4 field
definitions: BeginString (8) is "always first field in message"; BodyLength (9) is "always
second field" and is the "message length, in bytes, forward to the CheckSum field"; CheckSum
(10) is "always last field", "always defined as three characters", and with its delimiter
ends the message. The checksum is the sum of every byte before the CheckSum field, modulo
256 (QuickFIX computes it that way). Data fields may contain SOH in their value and are
"always immediately preceded by a length field" that gives the number of bytes.

The program frames a message out of a stream, verifies length and checksum, iterates the
fields without allocating, handles a data field, and encodes into a caller's buffer.

```rust
//! A FIX tag=value framer, field iterator and encoder that never allocate: every
//! value is a sub-slice of the receive buffer, and the encoder writes into a caller buffer.
#![forbid(unsafe_code)]

const SOH: u8 = 0x01;
/// Refuse absurd lengths before waiting for that many bytes.
const MAX_BODY_LENGTH: usize = 64 * 1024;
/// `10=ddd` plus the delimiter.
const TRAILER_LENGTH: usize = 7;
/// Length tag and data tag of the fields whose value may contain the delimiter.
/// Extend from the dictionary of the session: 95/96 is RawDataLength/RawData.
const DATA_FIELDS: [(u32, u32); 1] = [(95, 96)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixError {
    /// The buffer does not start with `8=`.
    NoBeginString,
    /// The second field is not a valid `9=<digits>`.
    BadBodyLength,
    /// BodyLength does not lead to a `10=ddd` trailer.
    NoTrailer,
    BadChecksum {
        computed: u8,
        received: u8,
    },
    /// A field is not `<digits>=<value><SOH>`.
    BadField,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field<'a> {
    pub tag: u32,
    pub value: &'a [u8],
}

/// One complete, checksum-verified message inside the receive buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message<'a> {
    begin_string: &'a [u8],
    /// The fields counted by BodyLength: from after `9=n<SOH>` up to the trailer.
    body: &'a [u8],
}

/// ASCII digits to an integer, with no sign, no white space and no overflow.
fn parse_u32(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0_u32, |value, &digit| {
        let digit = digit.checked_sub(b'0').filter(|&d| d <= 9)?;
        value.checked_mul(10)?.checked_add(u32::from(digit))
    })
}

/// Splits `tag=value<SOH>` off the front. Returns the field and what follows it.
fn split_field(bytes: &[u8]) -> Option<(Field<'_>, &[u8])> {
    let equals = bytes.iter().position(|&byte| byte == b'=')?;
    let tag = parse_u32(&bytes[..equals])?;
    let rest = &bytes[equals + 1..];
    let end = rest.iter().position(|&byte| byte == SOH)?;
    let value = &rest[..end];
    Some((Field { tag, value }, &rest[end + 1..]))
}

/// Tries to take one message from the front of `buffer`.
///
/// `Ok(None)`: the message is not complete yet, read more and call again.
/// `Ok(Some((message, consumed)))`: `consumed` bytes belong to this message.
pub fn next_message(buffer: &[u8]) -> Result<Option<(Message<'_>, usize)>, FixError> {
    // Not enough to decide anything: `8=` may still arrive.
    if buffer.len() < 2 {
        return Ok(None);
    }
    if !buffer.starts_with(b"8=") {
        return Err(FixError::NoBeginString);
    }
    let Some((begin, after_begin)) = split_field(buffer) else {
        return Ok(None);
    };
    if after_begin.len() < 2 {
        return Ok(None);
    }
    if !after_begin.starts_with(b"9=") {
        return Err(FixError::BadBodyLength);
    }
    let Some(length_end) = after_begin.iter().position(|&byte| byte == SOH) else {
        // No delimiter yet. Ten digits without one cannot be a valid length.
        return if after_begin.len() > 12 {
            Err(FixError::BadBodyLength)
        } else {
            Ok(None)
        };
    };
    let body_length = parse_u32(&after_begin[2..length_end])
        .map(|length| length as usize)
        .filter(|&length| length <= MAX_BODY_LENGTH)
        .ok_or(FixError::BadBodyLength)?;

    let body_start = buffer.len() - after_begin.len() + length_end + 1;
    let trailer_start = body_start + body_length;
    let end = trailer_start + TRAILER_LENGTH;
    let Some(trailer) = buffer.get(trailer_start..end) else {
        return Ok(None);
    };
    let [b'1', b'0', b'=', digits @ .., SOH] = trailer else {
        return Err(FixError::NoTrailer);
    };
    let received = parse_u32(digits)
        .and_then(|value| u8::try_from(value).ok())
        .ok_or(FixError::NoTrailer)?;

    // Every byte before the CheckSum field, delimiters included, modulo 256.
    let computed = buffer[..trailer_start]
        .iter()
        .fold(0_u8, |sum, &byte| sum.wrapping_add(byte));
    if computed != received {
        return Err(FixError::BadChecksum { computed, received });
    }
    let message = Message {
        begin_string: begin.value,
        body: &buffer[body_start..trailer_start],
    };
    Ok(Some((message, end)))
}

impl<'a> Message<'a> {
    pub fn begin_string(&self) -> &'a [u8] {
        self.begin_string
    }

    /// The fields in wire order. A hot path walks them once and matches on the tag.
    pub fn fields(&self) -> Fields<'a> {
        Fields {
            rest: self.body,
            data_length: None,
        }
    }

    /// First occurrence of a tag: a linear scan, for the few lookups outside the main walk.
    pub fn get(&self, tag: u32) -> Option<&'a [u8]> {
        self.fields()
            .filter_map(Result::ok)
            .find(|field| field.tag == tag)
            .map(|field| field.value)
    }
}

pub struct Fields<'a> {
    rest: &'a [u8],
    /// Set by a length field: the data tag that must follow, and its byte count.
    data_length: Option<(u32, usize)>,
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<Field<'a>, FixError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let field = match self.data_length.take() {
            // The value is taken by length: it may contain the delimiter.
            Some((data_tag, length)) => self.split_data_field(data_tag, length),
            None => split_field(self.rest),
        };
        let Some((field, rest)) = field else {
            self.rest = &[];
            return Some(Err(FixError::BadField));
        };
        self.rest = rest;
        if let Some(&(_, data_tag)) = DATA_FIELDS.iter().find(|(length, _)| *length == field.tag) {
            let Some(length) = parse_u32(field.value) else {
                self.rest = &[];
                return Some(Err(FixError::BadField));
            };
            self.data_length = Some((data_tag, length as usize));
        }
        Some(Ok(field))
    }
}

impl<'a> Fields<'a> {
    fn split_data_field(&self, data_tag: u32, length: usize) -> Option<(Field<'a>, &'a [u8])> {
        let equals = self.rest.iter().position(|&byte| byte == b'=')?;
        if parse_u32(&self.rest[..equals])? != data_tag {
            return None;
        }
        let rest = &self.rest[equals + 1..];
        let (value, after) = rest.split_at_checked(length)?;
        let after = after.strip_prefix(&[SOH])?;
        Some((
            Field {
                tag: data_tag,
                value,
            },
            after,
        ))
    }
}

/// Appends to a caller-provided buffer and fails instead of growing.
struct Cursor<'a> {
    buffer: &'a mut [u8],
    used: usize,
}

impl Cursor<'_> {
    fn put(&mut self, bytes: &[u8]) -> Option<()> {
        let end = self.used.checked_add(bytes.len())?;
        self.buffer.get_mut(self.used..end)?.copy_from_slice(bytes);
        self.used = end;
        Some(())
    }

    fn put_number(&mut self, mut value: u32, min_digits: usize) -> Option<()> {
        let mut digits = [b'0'; 10];
        let mut start = digits.len();
        while value > 0 || digits.len() - start < min_digits.max(1) {
            start -= 1;
            digits[start] = b'0' + (value % 10) as u8;
            value /= 10;
        }
        self.put(&digits[start..])
    }
}

/// Writes `8=..|9=..|<body>|10=..|` into `out`. `body` is the already encoded fields
/// from MsgType on, each ending in SOH. Returns the length, or `None` if `out` is too small.
pub fn encode(begin_string: &[u8], body: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut cursor = Cursor {
        buffer: out,
        used: 0,
    };
    cursor.put(b"8=")?;
    cursor.put(begin_string)?;
    cursor.put(&[SOH])?;
    cursor.put(b"9=")?;
    cursor.put_number(u32::try_from(body.len()).ok()?, 1)?;
    cursor.put(&[SOH])?;
    cursor.put(body)?;
    let checksum = cursor.buffer[..cursor.used]
        .iter()
        .fold(0_u8, |sum, &byte| sum.wrapping_add(byte));
    cursor.put(b"10=")?;
    cursor.put_number(u32::from(checksum), 3)?;
    cursor.put(&[SOH])?;
    Some(cursor.used)
}

fn main() {
    // A NewOrderSingle body, with `|` standing for SOH in the source text only.
    let body = b"35=D|49=BUYSIDE|56=VENUE|34=42|11=ORD-7|55=MSFT|54=1|38=300|44=412.34|"
        .map(|byte| if byte == b'|' { SOH } else { byte });
    let mut wire = [0_u8; 256];
    let first = encode(b"FIX.4.4", &body, &mut wire).expect("the buffer is large enough");
    // A second message directly behind it, with a data field that contains SOH.
    let logon =
        b"35=A|34=1|95=5|96=a\x01b=c|108=30|".map(|byte| if byte == b'|' { SOH } else { byte });
    let second = encode(b"FIX.4.4", &logon, &mut wire[first..]).expect("large enough");
    let stream = &wire[..first + second];

    // Framing: nothing is returned until the whole message is in the buffer.
    for cut in 0..first {
        assert!(matches!(next_message(&stream[..cut]), Ok(None)));
    }
    let (order, consumed) = next_message(stream).expect("valid").expect("complete");
    assert_eq!(consumed, first);
    assert_eq!(order.begin_string(), b"FIX.4.4");

    // One walk over the fields, matching on the tag.
    let (mut quantity, mut symbol, mut count) = (0, &b""[..], 0);
    for field in order.fields() {
        let field = field.expect("well formed");
        count += 1;
        match field.tag {
            38 => quantity = parse_u32(field.value).expect("digits"),
            55 => symbol = field.value,
            _ => {}
        }
    }
    assert_eq!((quantity, symbol, count), (300, &b"MSFT"[..], 9));
    assert_eq!(order.get(35), Some(&b"D"[..]));
    assert_eq!(order.get(44), Some(&b"412.34"[..]));
    assert_eq!(order.get(9999), None);

    let (logon, consumed) = next_message(&stream[first..])
        .expect("valid")
        .expect("complete");
    assert_eq!(consumed, second);
    assert_eq!(logon.get(96), Some(&b"a\x01b=c"[..]));
    assert_eq!(logon.get(108), Some(&b"30"[..]));

    // One flipped byte is caught by the checksum.
    let mut damaged = [0_u8; 256];
    damaged[..first].copy_from_slice(&stream[..first]);
    damaged[30] ^= 0x01;
    assert!(matches!(
        next_message(&damaged[..first]),
        Err(FixError::BadChecksum { .. })
    ));
    assert_eq!(next_message(b"9=5\x01"), Err(FixError::NoBeginString));
    assert!(encode(b"FIX.4.4", &body, &mut [0_u8; 16]).is_none());
    println!("{first} + {second} bytes framed, parsed and verified");
}
```
- **`BodyLength` does the framing, the checksum does the validation.** Searching for
  `10=` to find the end is wrong: those bytes can occur inside a data field.
- **Bound `BodyLength`** before waiting for that many bytes. Also bound how long a message
  with a plausible header may stay incomplete; the example leaves that to the caller.
- **One pass over the fields with a `match` on the tag** is the hot-path shape. `get(tag)` is
  a linear scan, fine for a few lookups, wrong as the main access path.
- **Values are `&[u8]`.** Parse digits to integers directly (`parse_u32` above; the crate
  `atoi` 3.1.1 does the same for all integer types); do not go through `str::from_utf8` and
  `parse` unless the field is really text. Prices are decimal text: parse into a scaled
  integer.
- **The scans are byte searches.** `memchr` (2.8.4) provides vectorised search for one byte;
  with fields of a few bytes each the simple loop is hard to beat, so measure before adding
  it.
- **Encoding**: keep the constant part of each message type ready in a buffer and patch in
  sequence number, body length and checksum; format numbers with a digit loop as above or
  with `itoa` (1.0.19). Do not build an order with `format!`.
- **Repeating groups** need the dictionary (which tag starts a group, which tags belong to
  it); the iterator above gives you the fields in order, which is what a group parser
  consumes.
- This is the encoding layer only. A FIX session (logon, heartbeats, sequence numbers, resend
  requests, gap fill) is a state machine on top; that is what an engine provides.

### FIX engines in Rust

| Crate | Latest release | Last commit | What its documentation says | Assessment |
|---|---|---|---|---|
| `fefix` (FerrumFIX) | 0.7.0, 2021-10-26 | 2026-04-15 | "currently under heavy development and wildly unstable, so all interested parties should refrain from using it in production prior to its 1.0 release". Tag-value and JSON encodings, FIX 4.2, 4.4 and 5.0 SP2 dictionaries, code generation | No release in five years. Useful to read; not a dependency for production |
| `rustyfix` | 0.7.4, 2025-07-14 | 2025-07-14 | A fork of FerrumFIX, with the same warning in its README | 129 downloads in 90 days |
| `hotfix` | 0.13.0, 2026-09-12 (MIT) | 2026-09-12 | "A FIX engine written in Rust for buy-side applications": initiator workflows, FIX 4.4 "fully supported", session layer with resends, TCP with optional TLS (rustls), message stores, code generation for fields. Describes its performance as "roughly on par with various QuickFIX implementations" | Actively released, pre-1.0, small user base (about 1 000 downloads in 90 days). Depends on Tokio. Evaluate against your venue's session requirements |
| `quickfix` | 0.2.2, 2026-10-04, MSRV 1.86 | 2026-10-04 | An "unofficial binding" between the QuickFIX C++ library and Rust: session management, stores and validation are QuickFIX's | The mature session behaviour of QuickFIX with its allocation behaviour; a C++ build dependency. Read its licence field (`MIT OR Apache-1.1`) and QuickFIX's own licence |
| `fix-rs` | 0.2.1, 2017-04-17 | 2017-06-09 | | Abandoned |

None of these claims a latency figure that can be quoted, and none was benchmarked for this
skill. For a latency-critical order path the common structure is a hand-built encoder and
decoder for the handful of message types in use (as above), under a session layer taken from
an engine or written against the venue's specification and certified with the venue.

## 5. SBE (Simple Binary Encoding)

SBE is the FIX Trading Community's fixed-layout binary encoding: a message is a fixed block
of fields at fixed offsets, followed by repeating groups and variable-length data, described
by an XML schema. Byte order is a schema attribute (`byteOrder`); take it from the venue's
schema, never from habit.

- **The reference implementation** (repository `aeron-io/simple-binary-encoding`, release
  1.42.1 at the time of checking) lists "Java, C, C++, C#, Golang and Rust". Its README says
  of Rust: "The SBE Rust generator will produce 100% safe rust crates (no `unsafe` code will
  be generated). Generated crates do not have any dependencies on any libraries". The
  generator is the Java tool; generated code is checked in or produced by the build, which
  is a build-system decision for the repository.
- **Decoders are flyweights**: a cursor over the buffer with one accessor per field. Read
  fields in schema order, groups in order, variable-length data last; skipping is by the
  block-length fields, which is what lets old readers accept newer messages.
- **The crates.io names are not the generator.** The crate `sbe` (0.0.3) belongs to an
  unrelated author; `sbe-rust`, the name in the master guideline, does not exist on
  crates.io.

## 6. Aeron

Aeron is a messaging transport over UDP and shared-memory IPC, with a media driver process
and client libraries; release 1.54.3 was current at the time of checking.

| Crate | Latest release | What it is | Assessment |
|---|---|---|---|
| `rusteron-client` (with `rusteron-archive`, `rusteron-media-driver`) | 0.3.6, 2026-12-03 | Wrappers "over the Aeron C API" that keep Aeron's names and pass calls through with "minimal abstraction". The README states it is sponsored by a trading firm and has run in that firm's production system since early 2025 | The actively maintained choice. It is FFI: Aeron's own ownership, threading and polling rules apply, and the C library is built as part of the crate |
| `libaeron-sys` | 1.54.3, 2026-11-28 | Raw bindings that track Aeron's version numbers | For writing your own safe layer |
| `aeron-rs` | 0.1.8, 2025-01-15 (last commit 2026-04-08) | A client written in Rust that talks to the standard media driver | Slower release cadence; check protocol compatibility with the driver version you run |

The name `aeron-rust` from some lists does not exist on crates.io.

## 7. ITCH and OUCH in outline

- **TotalView-ITCH 5.0** is an outbound, order-level feed: fixed-length binary messages
  identified by a one-byte type, integers big-endian, timestamps in nanoseconds since
  midnight, prices as integers with implied decimals. It has no sequence number of its own:
  the transport (MoldUDP64 on multicast, SoupBinTCP on TCP) numbers the messages.
- **A decoder is section 2 repeated per message type** behind one `match` on the type byte,
  with a table of expected lengths checked before the cast.
- **Book building applies every message in sequence.** A gap means the book is wrong until
  recovery completes (`references/multicast-market-data.md`).
- **`itchy`** (0.3.4, 2025-01-07) is an ITCH 5.0 parser built on nom; its README describes it
  as zero-allocation; its documented entry point is `MessageStream::from_file`. It is a
  reasonable tool for analysing captures; for a feed handler, the dozen structs written with
  zerocopy keep the layout under your review.
- **OUCH** (order entry) is the same style of fixed-length messages over SoupBinTCP. Encode
  into a preallocated buffer per session.

## 8. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| Pointer cast from bytes to a struct | Undefined behaviour: misalignment, invalid values | `from_be_bytes`, `zerocopy`, `bytemuck` |
| Native integer fields in a wire struct | Wrong values on the other byte order; alignment requirement | Byte-order wrapper types, or explicit conversion |
| Indexing with a wire length | A remote-controlled panic | `get`, `split_at_checked`, `first_chunk` |
| `String::from_utf8(value.to_vec())` per field | An allocation and a validation per field | Keep `&[u8]`; compare bytes; parse digits directly |
| `HashMap<u32, String>` as the parsed FIX message | Allocations per message, hashing per lookup | One pass with a `match` on the tag |
| Finding the end of a FIX message by searching for `10=` | Breaks on data fields | Frame by `BodyLength`, verify the trailer |
| `f64` prices | Rounding differences between systems | A scaled integer and the scale from the specification |
| A `Vec` that grows with the frame length | Memory controlled by the peer | A fixed buffer and a maximum frame size |
| `read_exact` for header then body inside `select!` | A cancelled read loses bytes and desynchronises the stream | Buffer, then frame |
| Decoding into owned structs on the receive thread and sending them through an unbounded channel | Allocation per message and an unbounded queue | Decode in place and act, or pass fixed-size records through a preallocated ring |

## Sources

- docs.rs: zerocopy 0.8.66 (crate page, `FromBytes`, `TryFromBytes`, `Unaligned`,
  `byteorder`), bytemuck 1.25.2, nom 8.0.0 (crate page, `number`), winnow 1.0.5 (crate page,
  `binary`), bytes 1.12.2, tokio-util 0.7.20 (`codec`).
- Nasdaq: "Nasdaq TotalView-ITCH 5.0", "MoldUDP64 Protocol Specification V 1.00",
  "SoupBinTCP" (nasdaqtrader.com).
- FIX 4.4 field definitions for tags 8, 9, 10 and the `data` type, as reproduced in the
  OnixS FIX dictionary; checksum arithmetic from QuickFIX `src/C++/Message.h`.
- github.com/aeron-io/simple-binary-encoding (`README.md`, releases); FIX Trading Community,
  Simple Binary Encoding specification (message schema attributes).
- Repositories and crates.io entries: ferrumfix/ferrumfix, rusty-trading/rustyfix,
  Validus-Risk-Management/hotfix, arthurlm/quickfix-rs, gsrxyz/rusteron,
  UnitedTraders/aeron-rs, adwhit/itchy-rust; crates `libaeron-sys`, `atoi`, `memchr`, `itoa`.
- The Rust error index: E0793.
