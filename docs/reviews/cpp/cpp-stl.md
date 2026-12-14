# Log: cpp-stl

Written in phase 2 (kit 0.3.0, 2026-11-25 and 2026-11-26) with its sources listed at the end of each
reference file; it had no review log of its own until this revision.

Files: `kit/.claude/skills/cpp-stl/SKILL.md` and `references/invalidation.md`, `containers.md`,
`algorithms.md`, `ranges-and-views.md`, `strings-and-utilities.md`, `allocators-and-pmr.md`.

## Final revision (2026-11-30)

### How it was checked

- Every file was read from start to end.
- Pages fetched on 2026-11-30: eel.is/c++draft (`container.reqmts`, `sequence.reqmts`,
  `associative.reqmts.general`, `unord.req.general`, `string.require`, `list.ops`,
  `container.adaptors.general`, `algorithms.parallel.defns`, `structure.specifications`,
  `diff.cpp23`); timsong-cpp.github.io/cppwp/n4659 (`algorithms.parallel.exec`); en.cppreference.com
  (`container/deque`, `container/inplace_vector`, `container/inplace_vector/try_push_back`,
  `string/basic_string/to_string`, `compiler_support/20`); the libstdc++ manual (status, note 3);
  libcxx.llvm.org (C++17 status).
- Library support: the feature-test macro probe described in `docs/reviews/cpp-standards-family.md`
  (GCC 13 to 16, Clang 23.1 with libstdc++, libc++ 21 to 23, MSVC 19.51), plus compiles of
  `span::at`, a `range_adaptor_closure` adaptor, range formatting and the parallel algorithms.
- A measurement program (counting global `operator new` and a recording allocator) run on GCC 16.2,
  Clang 23.1 with `-stdlib=libc++` and MSVC 19.51 at `-O2` / `/O2`: `deque` block sizes for elements
  of 4, 8, 16, 64, 128, 256, 300, 512 and 1000 bytes; `std::string` capacity and `sizeof`; the
  in-place limit and `sizeof` of `std::function`; allocations for 1000 inserts into `map`, `list`,
  `unordered_map` (with and without `reserve`) and `vector` (with and without `reserve`).

### Changes

| File | Was | Now | Source |
|---|---|---|---|
| SKILL.md | "with `par_unseq` and `unseq` you must not lock or allocate at all" | must not call a library function that synchronizes with another call, such as locking a mutex; allocation is exempt in the standard but still a cost | N4659 [algorithms.parallel.exec] paragraph 5; current draft [algorithms.parallel.defns] paragraph 5 |
| algorithms.md | `par_unseq` obligations: "no mutex, no memory allocation or deallocation, no non-lock-free atomics" | no call of a vectorization-unsafe function (one that synchronizes with another call); allocation and deallocation exempt since C++17; the current draft also exempts lock-free atomic read-modify-write operations | the same two drafts. cppreference's execution-policy page is stricter than the standard here |
| SKILL.md, algorithms.md | libstdc++ parallel algorithms: only the manual's "depend on TBB, need `-ltbb`" | adds that without the TBB headers GCC 10 and later select a serial backend and run `par` sequentially, and GCC 9.1 does not compile | Compiler Explorer: GCC 9.1 fails, GCC 10.1 and 16.2 define `_PSTL_PAR_BACKEND_SERIAL` and run the example |
| SKILL.md | `to_string` (before C++26) "uses the C locale" | "`to_string` for floating point (before C++26) follows the current C locale" | cppreference `to_string` ("relies on the current C locale"; integer overloads do not) |
| SKILL.md | library table: `ranges::to` in libstdc++ "15" | "14 (container `from_range` constructors: 15)" | `__cpp_lib_ranges_to_container` defined on GCC 14.1, `__cpp_lib_containers_ranges` from 15.1 |
| ranges-and-views.md | `ranges::to` libstdc++ "15 (partial in 14)"; `range_adaptor_closure` libstdc++ "14" | "14 (the containers' `from_range` constructors: 15)"; "13" | macro probes; a `range_adaptor_closure` adaptor compiles and runs on GCC 13.1, fails on 12.4; on libc++ 19.1, not 18.1 |
| SKILL.md | no hot-path guidance on containers; SSO "not specified" only | section 1: count allocations too (node containers per element, MSVC `deque`, growth), pointing to `containers.md`; strings: the measured SSO capacities | measurement program above |
| SKILL.md | "Related skills" without paths | in-repo paths, plus `cpp-memory-allocators` and `cpp-templates-generic-programming` | REVISE item 6 |
| containers.md | `deque` block size: "cppreference reports ... 8 times the element size in libstdc++ and the larger of 16 times the element size and 4096 bytes in libc++" | measured: libstdc++ 16 `512 / sizeof(T)` elements per block (at least one), libc++ 23 4096 bytes or 16 elements, whichever is larger, MSVC STL 19.51 16 bytes of elements (one element once it is larger than 8 bytes). cppreference's "8 times the object size" describes the memory of a one-element deque, not the block size, and does not match libstdc++'s 512-byte blocks | recording allocator on the three libraries |
| containers.md | no hot-path section | "On a hot path": a table of measured allocation counts (1000 inserts: 1000 node allocations on all three for `map` and `list`, plus one at construction on MSVC; `unordered_map` 1007 / 1010 / 1005 without `reserve`, 1000 with it; `vector` 11 / 11 / 18 reallocations without `reserve`, 0 with it) and what follows (pool or flat container, `reserve` unordered containers, MSVC `deque`, how to prove it) | measurement program above; `.claude/rules/hot-path.md` |
| containers.md | `inplace_vector` `try_` functions: "cppreference documents ... `std::optional<reference>`; check the library" | `std::optional<reference>` from `__cpp_lib_inplace_vector` `202603L` (libstdc++ 16 reports it), a pointer in earlier drafts; testing the result for emptiness works with both | cppreference `inplace_vector/try_push_back` (feature-test table); macro probe |
| invalidation.md | `list`/`forward_list` `clear`: `end()` "valid" | cppreference says valid, the draft's general rule for `clear` ([sequence.reqmts] paragraph 54) says it may be invalidated: do not rely on it | eel.is/c++draft/sequence.reqmts |
| strings-and-utilities.md | SSO "not specified" only | adds the measured capacities (15 / 22 / 15 characters, `sizeof` 32 / 24 / 32) and the hot-path consequence | measurement program above; agrees with FACTS.md |
| strings-and-utilities.md | "`optional` ... cannot hold references" | adds that the C++26 draft has `std::optional<T&>` (`__cpp_lib_optional` 202506L, libstdc++ 16, libc++ 22) | macro probe; `.claude/skills/cpp-standards/references/cpp26.md` |
| strings-and-utilities.md | "In C++26 `*o` and `*e` on an empty object become a contract violation in a hardened implementation" | C++26 draft: hardened precondition; a hardened implementation stops the program, any other has undefined behaviour | eel.is/c++draft/structure.specifications ("evaluated with a terminating semantic"; otherwise undefined behaviour) |
| strings-and-utilities.md | function wrappers "may allocate" only | the measured `sizeof` and in-place limits of `std::function` (32 / 48 / 64 bytes; 16 bytes and trivially copyable only / 24 / 48) | measurement program above; agrees with FACTS.md |
| allocators-and-pmr.md | "all its instances are equal (`is_always_equal`)" | names `allocator_traits<std::allocator<T>>::is_always_equal` and says the member `allocator<T>::is_always_equal` is removed in the C++26 draft | eel.is/c++draft/diff.cpp23 |

### Re-verified and found correct

- Paragraph numbers cited against the current draft: [container.reqmts] 64 (allocator-aware
  containers, `select_on_container_copy_construction`), 66 (exception guarantees), 67 (nothing is
  invalidated unless specified); [associative.reqmts.general] 175 and 176; [unord.req.general] 9 and
  242 to 244; [string.require] 4; [list.ops] 2 (`splice` with unequal allocators is undefined);
  [container.adaptors.general] 5. The `merge` rule (iterators keep working when both containers have
  the same iterator type) is [associative.reqmts.general] 115.
- `inplace_vector`: insertion past `N` throws `std::bad_alloc`; moving or swapping invalidates all
  iterators, an iterator keeps pointing at the same slot; `push_back` and the `try_`/`unchecked_`
  forms invalidate only `end()` (cppreference).
- Library rows of the SKILL.md table and of `ranges-and-views.md`: heterogeneous unordered lookup;
  `expected` 12, `print` 14; `zip`, `enumerate`, `stride`, `join_with`, `chunk_by`, `repeat`,
  `as_rvalue`, `adjacent` in libc++ 23 (`enumerate`, `stride` and `fold` only from 23, `zip` from 22);
  `chunk`, `slide`, `cartesian_product`, `as_const` absent from libc++ 23; `flat_map`/`flat_set`
  libstdc++ 15, libc++ 21 has both; `mdspan` libstdc++ 16; `move_only_function` and `generator` not in
  libc++ 23; heterogeneous `erase`/`extract` (`__cpp_lib_associative_heterogeneous_erasure`) in
  libstdc++ 16 and MSVC, not libc++ 23; heterogeneous insertion libstdc++ 16 only; `inplace_vector`,
  `function_ref`, `copyable_function` libstdc++ 16 only; `views::concat` libstdc++ 15 and libc++ 23;
  `ranges::starts_with`/`ends_with` libstdc++ 16; `span::at` compiles on libc++ 23 (which still
  reports `__cpp_lib_span` 202002L) and fails on MSVC 19.51.
- Strings: `to_string` before C++26 is `sprintf("%f")` for floating point; from C++26 it is
  `std::format("{}", value)`.
- Every hot-path number added agrees with FACTS.md (`std::function` 16 / 24 / 48 bytes in place,
  `sizeof` 32 / 48 / 64; SSO 15 / 22 / 15) and with `.claude/skills/code-reviewer-cpp/references/hot-path-review.md`.

### Compiled

Every C++ block was extracted from the files as they stand after this revision and compiled through the
Compiler Explorer API on six configurations: GCC 16.2, Clang 23.1 with Compiler Explorer's libstdc++ 15,
Clang 23.1 with `-stdlib=libc++` (libc++ 23), all with `-std=c++NN -Wall -Wextra -Wpedantic -Werror
-pthread -O2`; MSVC 19.51 with `/std:c++NN` (`c++latest` for C++23 and C++26) `/W4 /WX /permissive-
/EHsc /O2`; and GCC 16.2 and Clang 23.1 with `-O1 -g -fsanitize=address,undefined
-fno-sanitize-recover=all`. Every block has `main` and was run on all six, MSVC included.

| File | Blocks | Result |
|---|---|---|
| SKILL.md | 1 | all pass |
| algorithms.md | 4 | all pass, except the parallel-algorithms block on libc++ 23 without `-fexperimental-library`, as the file states |
| allocators-and-pmr.md | 1 | all pass |
| containers.md | 9 | all pass, except as the file states: the `flat_map`/`mdspan` block needs `<mdspan>`, which Compiler Explorer's libstdc++ 15 for Clang lacks; the `inplace_vector` block builds on GCC 16.2 only |
| invalidation.md | 1 | all pass |
| ranges-and-views.md | 2 | all pass |
| strings-and-utilities.md | 7 | all pass, except as the file states: no `std::move_only_function` in libc++ 23; the `function_ref` block builds on GCC 16.2 only |

The three blocks changed afterwards (see "Second pass" below) were compiled again on the six
configurations.

### Second pass: side effects in `assert`, ignored results, `NDEBUG`

At the coordinator's request every block was searched for a call with side effects inside `assert`
(which `NDEBUG` removes together with its argument) and for an ignored return value of a call that can
fail. Changes:

| File | Was | Now |
|---|---|---|
| strings-and-utilities.md, block 2 | `bool parse_port(std::string_view, int& port)` called inside six `assert`s (it writes `port`); `assert(std::to_chars(tiny, ...).ec == ...)` (the call writes `tiny`) | `parse_port` returns `std::optional<int>`, so the calls inside `assert` have no side effect (and the function now follows F.20); the `to_chars` call is made before the `assert` and its result checked there |
| invalidation.md, block 1 | `ages.insert(std::move(node));` with the `insert_return_type` ignored (the insertion fails when the key exists) | the result is kept and `placed.inserted` is part of the check |
| containers.md, heterogeneous-lookup block | the first `owners.try_emplace(...)` ignored whether it inserted | its `.second` is kept and checked |

Left as written: `seen.insert` of a duplicate in the hash example (refusing the duplicate is the
point, and the size is checked), `insert_or_assign` (always succeeds), and `std::ranges::distance` of
a `filter` view inside `assert` (it fills the view's cache, which nothing reads afterwards).

The three changed blocks were compiled and run again on the six configurations: all pass. Then every
block was built with `-DNDEBUG` on GCC 16.2, Clang 23.1 with libc++ and MSVC 19.51 (`/DNDEBUG`), with
warnings as errors except for unused variables (`-Wno-unused-variable -Wno-unused-but-set-variable`,
`/wd4189 /wd4101`): the examples are checks written as assertions, so without them the values they
compute are unused, which is expected. All blocks compiled and ran with exit code 0, apart from the
library gaps listed above (parallel algorithms, `inplace_vector`, `move_only_function` and
`function_ref` on the libraries that lack them). Compiler Explorer executes MSVC programs, and the
MSVC builds were run in both passes.

### Not settled, and for the coordinator

- Nothing is left marked "unconfirmed".
- cppreference's `deque` page gives "8 times the object size on 64-bit libstdc++" as the memory of a
  one-element deque; the measured libstdc++ block is 512 bytes. The page is not a source for block
  sizes; the kit now gives measured values.
