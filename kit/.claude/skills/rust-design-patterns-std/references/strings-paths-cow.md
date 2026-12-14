# Strings, OS strings, paths and `Cow`

Which text type to use where, what each costs, and the mistakes that panic, allocate or let
input escape a directory. Rust 1.100; sources are the pages of `str`, `String`, `std::ffi`,
`OsStr`, `Path`, `PathBuf` and `Cow`, the Rust 1.77.0 release notes, and the crates' own
documentation where a crate is named. `Cow` basics are in
`.claude/skills/rust-idioms/references/ownership.md`.

## The types

| Type | What it is | Allocates? |
|---|---|---|
| `&str` | A borrowed UTF-8 slice: pointer and length | No |
| `String` | An owned, growable UTF-8 buffer: pointer, length, capacity. The documentation says the buffer "is always stored on the heap": there is no small-string optimisation, unlike the common C++ libraries | On growth |
| `Box<str>`, `Arc<str>`, `Rc<str>` | An owned, fixed string: pointer and length, no capacity | Once, when made |
| `Cow<'a, str>` | Either a `&'a str` or a `String`; dereferences to `str` | Only when it holds the owned form |
| `&OsStr`, `OsString` | Strings as the operating system gives them: a superset of UTF-8 on every platform (the `std::ffi` page) | Like `str` and `String` |
| `&Path`, `PathBuf` | An `OsStr` with path syntax | Like `OsStr` and `OsString` |
| `&CStr`, `CString` | Nul-terminated bytes for C; `c"..."` literals since Rust 1.77 | `CString::new` allocates and scans for interior nul bytes |

Choose by what the data is, not by what is convenient to call: text the program produces or
validated input is `str`; file names, arguments and environment variables are `OsStr` until
checked; anything crossing to C is `CStr`. Conversions go one way cheaply (`str` to `OsStr` to
`Path` is free) and the other way with a check (`to_str` returns `Option`, `to_string_lossy`
returns a `Cow` that allocates only when it must replace invalid data).

## UTF-8, bytes and characters

- **Lengths and indexes are in bytes.** `"Zürich".len()` is 7; `chars().count()` is 6 and walks
  the whole string. `chars().nth(i)` is O(i).
- **Slicing at a byte that is not a character boundary panics.** `s.get(a..b)` returns `None`
  instead; `is_char_boundary` (1.9), `floor_char_boundary` and `ceil_char_boundary` (1.91) find
  a safe cut. Truncating a log field "to 64 bytes" with `&s[..64]` is a panic waiting for the
  first non-ASCII character.
- **A `char` is a Unicode scalar value, not what a reader sees as a character.** Grapheme
  clusters need a crate (`unicode-segmentation` 1.13, Unicode Standard Annex 29); the standard
  library has no segmentation.
- **Case mapping can change the length**: `"straße".to_uppercase()` is `"STRASSE"`. The ASCII
  forms (`to_ascii_uppercase`, `make_ascii_uppercase` in place, `eq_ignore_ascii_case`) keep
  the length, do not allocate when done in place, and are what protocols with ASCII keywords
  need.
- **Decoding bytes**: `str::from_utf8` borrows and reports `valid_up_to` on error;
  `String::from_utf8` reuses the `Vec`; `String::from_utf8_lossy` returns `Cow::Borrowed` when
  the input is valid; `String::from_utf8_lossy_owned` (1.99) takes a `Vec<u8>` and, per its
  documentation, does not guarantee to reuse it. `from_utf8_unchecked` is `unsafe`: a `str`
  that is not UTF-8 breaks the invariant every `str` method relies on.
- **Byte-level work is often enough.** Wire protocols with ASCII delimiters can be parsed on
  `&[u8]` with `split`, `position`, `strip_prefix` and the slice pattern methods, converting to
  `str` only for fields that are text. `memchr` 2.8 provides SIMD byte search on x86-64,
  AArch64 and wasm32 (its description); the standard library's own `find` has no such promise.

## Building strings without allocating per message

- `format!` and `to_string` allocate every time. `write!` into a `String` (or any
  `fmt::Write`) appends to its buffer; `clear` keeps the capacity, so one buffer serves every
  message once it is large enough.
- `push_str`, `extend_from_within` (1.87) and `insert_str` reuse the buffer; `insert_str`
  shifts the tail (O(n)).
- `String::into_boxed_str` drops the capacity word and any spare capacity; `Arc<str>` is one
  allocation shared by many readers, useful for symbols or names read on many threads. Turning a
  `String` into an `Arc<str>` copies the bytes into the new allocation.
- Short identifiers on a hot path are better as fixed-size inline values (`[u8; N]` plus a
  length) or as integer ids from an interning table built at start-up: copying and comparing
  them never touches the heap. `references/patterns-types.md` has a `Symbol` built that way.

## Paths: the rules that matter for correctness and security

- **`join` and `push` with an absolute path replace the base** (`/srv/data` joined with
  `/etc/passwd` is `/etc/passwd`). On Windows, a path with a root but no prefix replaces
  everything except the prefix. Clippy's `join_absolute_paths` (group `suspicious`, on by
  default in 1.100) flags a literal that starts with a separator; it cannot see input.
- **`components` normalises only a little**: repeated separators and `.` (except at the start)
  disappear, `..` stays, because a symbolic link could make `a/b/..` differ from `a`. Nothing in
  `Path` resolves `..`; `canonicalize` does, by asking the file system, so the path must exist.
- **`starts_with` compares whole components**: `/etc/passwd` starts with `/etc`, `/etcx` does
  not.
- **`canonicalize` on Windows returns an extended-length path** (`\\?\` form), which other
  programs may not accept and which only accepts backslash-separated joins (its
  documentation).
- **`Path::exists` turns every error into `false`**; `try_exists` (1.63) reports the error.
- **Checking a path and then opening it is a race** (the `std::fs` page's TOCTOU section): open
  first and work on the handle, use `File::create_new` (1.77) instead of "check, then create".

A path from outside the program is joined only after checking every component, as
`join_inside` below does. That stops `..`, absolute paths and Windows prefixes; it does not stop
a symbolic link inside the base directory that points elsewhere. Where that matters, open the
result and check the opened file's canonical path, or confine the process with the operating
system's tools.

## The example

Built and run on the Rust Playground (stable 1.100.1, debug and release), clean under Clippy
and rustfmt.

```rust
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

/// Escapes `"` and `\` for a quoted field. Borrows the input when nothing needs escaping,
/// which is the common case, so most calls allocate nothing.
fn escape(field: &str) -> Cow<'_, str> {
    if !field.contains(['"', '\\']) {
        return Cow::Borrowed(field);
    }
    let mut out = String::with_capacity(field.len() + 4);
    for c in field.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    Cow::Owned(out)
}

/// At most `max` bytes of `text`, cut at a character boundary (Rust 1.91).
fn clip(text: &str, max: usize) -> &str {
    let end = text.floor_char_boundary(max);
    // `end` is a character boundary no greater than `text.len()`, so `get` succeeds.
    text.get(..end).unwrap_or(text)
}

/// Joins a relative path from outside the program under `base`, refusing anything that
/// could leave it: an absolute path or prefix replaces `base`, `..` climbs out of it.
fn join_inside(base: &Path, untrusted: &str) -> Option<PathBuf> {
    let mut joined = base.to_path_buf();
    for part in Path::new(untrusted).components() {
        match part {
            Component::Normal(name) => joined.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(joined)
}

fn main() {
    // Lengths are in bytes; characters are counted by walking the UTF-8.
    let city = "Zürich";
    assert_eq!((city.len(), city.chars().count()), (7, 6));
    assert_eq!(city.get(..2), None); // byte 2 is inside 'ü': no panic, just `None`
    assert_eq!(clip(city, 2), "Z");
    assert_eq!(clip(city, 3), "Zü");
    // Case mapping can change the length.
    assert_eq!("straße".to_uppercase(), "STRASSE");

    assert!(matches!(escape("plain"), Cow::Borrowed("plain")));
    assert_eq!(escape(r#"say "hi""#), r#"say \"hi\""#);

    // Invalid UTF-8: the error says how much was valid; the lossy form borrows when it can.
    let bytes: Vec<u8> = b"ok".iter().copied().chain([0xff, b'!']).collect();
    let error = std::str::from_utf8(&bytes).unwrap_err();
    assert_eq!(error.valid_up_to(), 2);
    assert!(matches!(
        String::from_utf8_lossy(b"fine"),
        Cow::Borrowed("fine")
    ));
    assert_eq!(String::from_utf8_lossy(&bytes), "ok\u{FFFD}!");

    // One buffer for many lines: `clear` keeps the capacity, `write!` appends in place.
    let mut line = String::with_capacity(64);
    let capacity = line.capacity();
    for (id, price) in [(1_u32, 10_125_u64), (2, 9_950)] {
        line.clear();
        write!(line, "{id}:{price}").expect("formatting into a String does not fail");
        assert!(line.len() <= capacity);
    }
    assert_eq!(line, "2:9950");

    // `join` with an absolute path replaces the base (Unix shown; Windows adds prefix rules).
    let untrusted = "/etc/passwd";
    #[cfg(unix)]
    {
        #[expect(
            clippy::join_absolute_paths,
            reason = "the replacement is the point here"
        )]
        let joined = Path::new("/srv/data").join(untrusted);
        assert_eq!(joined, Path::new(untrusted));
    }
    assert_eq!(join_inside(Path::new("/srv/data"), untrusted), None);
    let base = Path::new("srv").join("data");
    assert_eq!(
        join_inside(&base, "2026/./ticks.csv"),
        Some(base.join("2026").join("ticks.csv"))
    );
    assert_eq!(join_inside(&base, "../secrets"), None);

    // `components` drops `.` and repeated separators but keeps `..`: no symlink is resolved.
    let parts: Vec<Component<'_>> = Path::new("a//./b/../c").components().collect();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[2], Component::ParentDir);

    // File names are `OsStr`, not `str`: compare and convert explicitly.
    let file = Path::new("ticks.CSV");
    let is_csv = file
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
    assert!(is_csv);
    assert_eq!(
        file.file_stem().map(|stem| stem.to_string_lossy()),
        Some(Cow::Borrowed("ticks"))
    );
}
```

## `Cow` as an API decision

- **Return `Cow<'_, str>` when most calls can hand back the input unchanged** (escaping,
  normalising, trimming a known prefix). The caller pays for an allocation only in the cases
  that need one, and the signature says so.
- **`to_mut` and `into_owned` clone when the value is borrowed** (the `Cow` documentation);
  call them only on the path that really changes the value.
- **Don't take `Cow` as a parameter just to be flexible**: `&str` accepts every borrowed case,
  and a function that keeps the value should take `String`. `Cow` parameters fit a constructor
  that stores either a `'static` default or a computed value.
- **`Cow<'static, str>`** is a good field type for names that are usually literals and
  occasionally built at run time: no allocation for the literal case.

## On a hot path

- Parse on `&[u8]` or `&str` slices of the receive buffer; convert to owned text only for what
  outlives the message.
- No `format!`, `to_string`, `to_owned` or `String` concatenation per message; `write!` into a
  kept buffer, off the hot thread if it is for logging.
- Compare identifiers as integers or fixed arrays, not as `String`s; hash them without
  allocating (`references/collections.md`, "Looking up without allocating").
- Never `println!` from the hot thread: every `Stdout` handle shares one buffer behind a lock,
  and a write is a system call (`references/io-fs-process.md`).
