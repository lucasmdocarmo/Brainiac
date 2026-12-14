#!/usr/bin/env python3
"""Plan a struct's memory layout before the code exists: padding, cache lines, false sharing.

Standard library only. `pahole` tells you what a compiled struct looks like; this tells you what
it will look like, which is more useful while you are still deciding.

  python3 struct_layout.py --fields "active:bool,price:f64,id:u32,name:ptr"
  python3 struct_layout.py --fields "a:u8,b:u64,c:u16" --reorder
  python3 struct_layout.py --fields "head:u64,tail:u64" --shared head,tail --line 64

Field syntax:  name:type   or   name:size:align  for anything not in the type table.
C++ lays out the members of a standard-layout class in declaration order, so field order is
your responsibility. Rust's default representation leaves field order unspecified and the
compiler is free to reorder (unless #[repr(C)]); the --reorder output shows a minimal-padding
order, not a promise about what rustc picks. For Rust the value of this script is the
cache-line and false-sharing analysis of a #[repr(C)] layout.

The model is the common 64-bit C ABI rule (x86-64 System V, AArch64, also Windows x64 for these
rules): each field is placed at the next offset that is a multiple of its alignment, and the
struct is padded at the end to a multiple of its largest field alignment. It does not model
bit-fields, #pragma pack, [[no_unique_address]], base classes or vtable pointers. Confirm the
real layout with pahole, static_assert(sizeof(T) == N) or core::mem::size_of.

The script only prints; it writes no files.
"""

from __future__ import annotations

import argparse
import sys
from typing import List, Tuple

# name -> (size, alignment) on LP64 targets (Linux and macOS on x86-64 / AArch64).
# Differences to know about:
#   long    is 4 bytes on 64-bit Windows (LLP64); use i64/u64 there.
#   string  is 32 bytes for std::string in libstdc++ 16 and in MSVC 19.51 (release build);
#           std::string in libc++ 23 and Rust String are 24 bytes: use `vec` (or name:24:8).
#   vec     is three pointers: std::vector in libstdc++, libc++ and MSVC, and Rust Vec.
#   slice / str are a pointer plus a length: std::span, std::string_view, Rust &[T] and &str.
#   i128 / u128 have alignment 16 on x86-64 (__int128 in GCC 16 and Clang 23; i128 in Rust 1.100).
TYPES = {
    "bool": (1, 1), "i8": (1, 1), "u8": (1, 1), "char": (1, 1),
    "i16": (2, 2), "u16": (2, 2), "short": (2, 2),
    "i32": (4, 4), "u32": (4, 4), "int": (4, 4), "f32": (4, 4), "float": (4, 4),
    "i64": (8, 8), "u64": (8, 8), "long": (8, 8), "f64": (8, 8), "double": (8, 8),
    "ptr": (8, 8), "usize": (8, 8), "isize": (8, 8), "ref": (8, 8),
    "i128": (16, 16), "u128": (16, 16), "f128": (16, 16),
    "slice": (16, 8), "str": (16, 8), "string": (32, 8), "vec": (24, 8),
    "m128": (16, 16), "m256": (32, 32), "m512": (64, 64),
    "atomic32": (4, 4), "atomic64": (8, 8),
}

Field = Tuple[str, int, int]  # (name, size, align)


def parse_fields(spec: str) -> List[Field]:
    out: List[Field] = []
    for item in spec.split(","):
        item = item.strip()
        if not item:
            continue
        parts = item.split(":")
        if len(parts) == 2:
            name, tname = parts[0].strip(), parts[1].strip().lower()
            if tname not in TYPES:
                raise SystemExit(
                    f"error: unknown type {tname!r}. Known: {', '.join(sorted(TYPES))}\n"
                    f"       or use name:size:align")
            size, align = TYPES[tname]
        elif len(parts) == 3:
            name = parts[0].strip()
            try:
                size, align = int(parts[1]), int(parts[2])
            except ValueError:
                raise SystemExit(f"error: size and alignment must be integers in {item!r}")
            if size < 0 or align < 1 or (align & (align - 1)) != 0:
                raise SystemExit(
                    f"error: in {item!r} the size must be >= 0 and the alignment a power of two")
            if size % align != 0:
                raise SystemExit(
                    f"error: in {item!r} the size must be a multiple of the alignment "
                    f"(true of every C++ and Rust type)")
        else:
            raise SystemExit(f"error: cannot parse field {item!r}")
        out.append((name, size, align))
    if not out:
        raise SystemExit("error: no fields given")
    return out


def lay_out(fields: List[Field]) -> Tuple[List[dict], int, int, int]:
    """Return (entries, total_size, struct_align, padding_bytes)."""
    offset = 0
    entries = []
    struct_align = max(a for _, _, a in fields)
    total_pad = 0
    for name, size, align in fields:
        pad = (-offset) % align
        if pad:
            entries.append({"kind": "pad", "name": "(padding)", "offset": offset, "size": pad})
            total_pad += pad
            offset += pad
        entries.append({"kind": "field", "name": name, "offset": offset,
                        "size": size, "align": align})
        offset += size
    tail = (-offset) % struct_align
    if tail:
        entries.append({"kind": "pad", "name": "(tail padding)", "offset": offset, "size": tail})
        total_pad += tail
        offset += tail
    return entries, offset, struct_align, total_pad


def render(entries: List[dict], total: int, align: int, pad: int, line: int,
           shared: List[str]) -> None:
    print(f"  {'offset':>7} {'size':>6} {'align':>6}  field")
    for e in entries:
        if e["kind"] == "pad":
            print(f"  {e['offset']:>7} {e['size']:>6} {'':>6}  {e['name']}")
        else:
            print(f"  {e['offset']:>7} {e['size']:>6} {e['align']:>6}  {e['name']}")
    print(f"\n  total size {total} B, alignment {align} B, padding {pad} B "
          f"({pad / total * 100 if total else 0:.1f}% wasted)")

    lines_spanned = (total + line - 1) // line
    print(f"  spans {lines_spanned} cache line(s) of {line} B"
          f"{'  ← a single element straddles lines; consider splitting or padding to a line multiple' if total > line and total % line else ''}")

    # cache-line occupancy diagram
    print(f"\n  cache-line map ({line} B per row, one character per byte):")
    marks = ["."] * (lines_spanned * line)
    letters = {}
    next_letter = ord("a")
    for e in entries:
        if e["kind"] == "field":
            letters[e["name"]] = chr(next_letter)
            for b in range(e["offset"], e["offset"] + e["size"]):
                marks[b] = chr(next_letter)
            next_letter += 1
        else:
            for b in range(e["offset"], e["offset"] + e["size"]):
                marks[b] = "-"
    for l in range(lines_spanned):
        row = "".join(marks[l * line:(l + 1) * line])
        print(f"    line {l}: [{row}]")
    print("    legend: '-' padding, '.' unused, letters are fields:")
    print("      " + ", ".join(f"{v}={k}" for k, v in letters.items()))

    if shared:
        print("\n  false-sharing check for concurrently written fields:")
        placed = {e["name"]: e for e in entries if e["kind"] == "field"}
        for name in shared:
            if name not in placed:
                print(f"    warning: --shared names '{name}', which is not a field; ignored.")

        def lines_of(e: dict) -> range:
            first = e["offset"] // line
            last = (e["offset"] + max(e["size"], 1) - 1) // line
            return range(first, last + 1)

        problems = []
        for i, a in enumerate(shared):
            for b in shared[i + 1:]:
                if a not in placed or b not in placed:
                    continue
                common = sorted(set(lines_of(placed[a])) & set(lines_of(placed[b])))
                if common:
                    problems.append((a, b, common[0]))
        if problems:
            for a, b, l in problems:
                print(f"    FALSE SHARING: '{a}' and '{b}' both touch cache line {l}.")
            print(f"    Fix: separate them by {line} B (C++: alignas({line}) or explicit padding;")
            print(f"         Rust: #[repr(align({line}))] or crossbeam_utils::CachePadded).")
            print("    Confirm empirically with `perf c2c record -a && perf c2c report`.")
        else:
            print("    OK: no two listed fields share a cache line within one object.")
        if total % line != 0:
            print(f"    Note: the object size ({total} B) is not a multiple of {line} B, so in an")
            print("    array, or next to another object, its first and last lines are shared with")
            print("    the neighbours. Align the whole type to the line size to rule that out.")
        print("    The line numbers assume the object starts on a cache-line boundary.")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fields", required=True,
                    help='comma-separated "name:type" or "name:size:align"')
    ap.add_argument("--line", type=int, default=64,
                    help="cache line size in bytes (64 on x86-64 and most AArch64 servers; some "
                         "cores use 128; check getconf LEVEL1_DCACHE_LINESIZE or lscpu)")
    ap.add_argument("--reorder", action="store_true",
                    help="also show a minimal-padding ordering (descending alignment)")
    ap.add_argument("--shared", default="",
                    help="comma-separated field names written by different threads; "
                         "checks for false sharing")
    args = ap.parse_args()

    fields = parse_fields(args.fields)
    shared = [s.strip() for s in args.shared.split(",") if s.strip()]

    print("\n=== Declared order (what C++ will produce) ===")
    entries, total, align, pad = lay_out(fields)
    render(entries, total, align, pad, args.line, shared)

    if args.reorder:
        # Descending alignment then descending size minimizes internal padding.
        best = sorted(fields, key=lambda f: (-f[2], -f[1], f[0]))
        print("\n=== Minimal-padding order ===")
        print("  " + ", ".join(n for n, _, _ in best))
        e2, t2, a2, p2 = lay_out(best)
        render(e2, t2, a2, p2, args.line, shared)
        if t2 < total:
            saved = total - t2
            print(f"\n  Reordering saves {saved} B per element ({saved / total * 100:.1f}%).")
            print(f"  At 10M elements that is {saved * 10e6 / 1e6:.1f} MB of traffic and footprint.")
        else:
            print("\n  Declared order is already minimal.")

    print("\n  Reminders:")
    print("   - Smaller is not automatically better: if shrinking a field forces conversions in")
    print("     the hot loop, measure both. The metric is bytes moved per useful operation.")
    print("   - If the hot loop reads only a subset of these fields, consider SoA or a hot/cold")
    print("     split instead of packing (see references/memory-and-cache.md).")
    print("   - Verify the real layout after compiling: `pahole -C <Struct> ./binary` for C++,")
    print("     `cargo +nightly rustc -- -Zprint-type-sizes` for Rust.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
