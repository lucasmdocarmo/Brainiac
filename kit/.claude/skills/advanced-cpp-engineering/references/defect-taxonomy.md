# C++ Defect Taxonomy — What to Look For, and How to Prove It

Organized by mechanism, not by symptom, because the fix generalizes from the mechanism. Each entry
carries the failure mode and the cheapest way to confirm it. Severity is the default; the project's
domain moves it (a slicing bug in a trading gateway outranks the same bug in a log formatter).

Use with `.claude/skills/code-reviewer-cpp/references/code-smell-catalog.md` (pattern-level smells)
and `.claude/skills/code-reviewer-cpp/assets/code-review-checklist.md` (the ordered gate). This
file is the language-mechanics half of the review.

Warning flags are GCC and Clang spellings unless a compiler is named; a flag marked (GCC) or
(Clang) exists only there. Behaviour is as of C++23 unless a standard is named.

## 1. Special members and value semantics

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Destructor declared, moves silently suppressed | Every "move" is a copy; hot paths allocate | High | grep for `~Foo()` in classes with no resource. `std::is_move_constructible_v<T>` does **not** detect it (true for a copy-only type); `static_assert(std::is_nothrow_move_constructible_v<T>)` does when the copy can throw |
| Move ctor/assign not `noexcept` | `vector` growth copies instead of moving, silently | High | `static_assert(std::is_nothrow_move_constructible_v<T>)`; clang-tidy `performance-noexcept-move-constructor` |
| Rule of 3/5 partially implemented | Double free or leak on copy | Critical | `-Wdeprecated-copy`; clang-tidy `cppcoreguidelines-special-member-functions` |
| Copy assignment does not handle self-assignment | Use-after-free when `a = a` occurs through aliases | High | read `operator=`; look for release-then-copy without a temporary |
| Copy assignment returns `void` or by value | Breaks chaining and generic code | Low | signature check |
| Shallow copy of an owning raw pointer | Double free | Critical | any class with `T*` member and no user-declared copy |
| Use-after-move | Reads a valid-but-unspecified value | High | clang-tidy `bugprone-use-after-move` |
| `return std::move(local)` | Defeats NRVO, adds a move | Low | grep `return std::move(` |
| Unconstrained forwarding constructor | Out-competes the copy constructor for non-const lvalues | Medium | `template <class T> Foo(T&&)` with no `requires`/`enable_if` |
| Pass-by-value of a large non-movable type | Copy per call | Medium | clang-tidy `performance-unnecessary-value-param` |

## 2. Lifetime and dangling

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| `string_view`/`span` outliving its owner | Read of freed memory, intermittent | Critical | ASan; `-Wdangling-gsl` (Clang); grep for `string_view` members |
| Reference data member bound to a temporary | Dangles when the full-expression that built the object ends | Critical | a constructor that stores a `const T&` parameter in a reference member. Binding the member directly to a temporary in the member-init list is ill-formed: Clang rejects it, GCC only warns (`-Wextra`), MSVC 19.51 is silent |
| Returning a reference or pointer to a local | UB when used, often "works" until inlining changes | Critical | `-Wreturn-local-addr` (GCC), `-Wreturn-stack-address` (Clang); ASan use-after-return (`ASAN_OPTIONS=detect_stack_use_after_return=1`, already on by default on Linux with Clang) |
| Lambda capturing `[&]` stored beyond the scope | Dangling capture | Critical | any `[&]` assigned to a member, a `std::function`, or posted to a queue |
| Iterator/reference invalidation after container mutation | Sporadic corruption | High | `-D_GLIBCXX_DEBUG` (libstdc++ debug mode tracks invalidated iterators); ASan for the reallocation case; look for `push_back` inside a range-`for` |
| Pointer into a `vector` kept across `reserve`/growth | Same | High | same |
| `shared_ptr` cycle | Leak, no crash | High | LeakSanitizer reports a cycle only once nothing reachable points into it (GCC 16.2 reported a two-node cycle at exit in a test); a cycle still referenced from a live object is not reported. Look for mutually-owning `shared_ptr` members - one side should be `weak_ptr` |
| `enable_shared_from_this` used on a stack object or before the first `shared_ptr` exists | `shared_from_this()` throws `std::bad_weak_ptr` | High | any `shared_from_this()` call; check the construction path |
| Two `shared_ptr` created from the same raw pointer | Double free | Critical | grep `shared_ptr<T>(raw)` where `raw` is not a fresh `new` |
| `unique_ptr<T[]>` vs `unique_ptr<T>` mismatch, `new[]`/`delete` mix | UB; typically heap corruption | Critical | `-fsanitize=address`; `-Wmismatched-new-delete` (GCC); grep `new .*\[` |

## 3. Inheritance and polymorphism

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Public base with non-virtual destructor, deleted polymorphically | UB, partial destruction, leak | Critical | `-Wnon-virtual-dtor`; clang-tidy `cppcoreguidelines-virtual-class-destructor` |
| Object slicing on by-value pass or container storage | Silent loss of derived state and behavior | High | no compiler warning catches it; clang-tidy `cppcoreguidelines-slicing`; look for `vector<Base>`, `void f(Base b)` |
| Virtual call in a constructor or destructor | Calls the version of the class being constructed or destroyed, never a more-derived override; UB if that version is pure | High | read constructors; Clang static analyzer `optin.cplusplus.VirtualCall` and `cplusplus.PureVirtualCall` |
| Override without `override` | A signature change silently creates a new function | Medium | `-Wsuggest-override`, `-Winconsistent-missing-override` (Clang) |
| Overload hidden by a same-named derived member | Calls resolve to the wrong function | Medium | `-Woverloaded-virtual`; missing `using Base::f;` |
| Inheritance used for code reuse, not substitutability | LSP violation; every caller downcasts (Core Guidelines C.120) | Medium | count `dynamic_cast` on the hierarchy; prefer composition |
| Protected data members | Invariant cannot be maintained by the base (Core Guidelines C.133) | Medium | grep `protected:` followed by data |

## 4. Exception safety

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Destructor that can throw | `std::terminate`: destructors are `noexcept` by default since C++11, so the exception cannot leave | Critical | any `throw`, or a call that can throw, in a `~T()` |
| Class owns two or more raw resources directly | Leaks the first if the second acquisition throws | High | count raw owning members |
| `try`/`catch` whose only job is cleanup | Works until an early `return` is added | Medium | every such block is a missing RAII type |
| Mutating operation whose commit step can throw | Claimed strong guarantee is false | High | read the operation: is everything after the last throwing call nothrow? |
| `catch (...)` that swallows | Failures disappear | High | grep; every one needs a comment justifying it |
| `catch` by value of a polymorphic exception | Slices the exception | Medium | `-Wcatch-value` (GCC, in `-Wall`; Clang 23.1 did not warn under `-Wall -Wextra`) |
| Throwing a pointer, or `throw new E{}` | Nobody is responsible for deleting the object; handlers for `E&` do not match | High | grep `throw new` |
| `noexcept` on a function that can throw | `std::terminate`; whether the stack is unwound first is implementation-defined | Critical | clang-tidy `bugprone-exception-escape` |
| Dynamic exception specification `throw(X)` | Removed in C++17 (an error on GCC and Clang, warning C5040 on MSVC). `throw()` was removed in C++20, but GCC 16.2, Clang 23.1 and MSVC 19.51 still accept it | Medium | grep |
| Error code ignored | Silent failure | High | `[[nodiscard]]` (C++17) missing; `-Wunused-result` |

## 5. Concurrency

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Data race on a non-atomic shared object | UB; the optimizer may cache or reorder the access | Critical | TSan |
| `volatile` used for thread synchronization | No ordering, no atomicity (Core Guidelines CP.8) | Critical | grep `volatile` outside MMIO/signal handlers |
| Lock acquired in inconsistent order across paths | Deadlock, only when the two paths interleave | Critical | TSan's lock-order detector (`TSAN_OPTIONS=detect_deadlocks=1`; on by default for C and C++ in current compiler-rt, described as experimental in its wiki); a written lock hierarchy; `std::scoped_lock` (C++17) for locks taken together |
| Mutex not held for the whole invariant, only per-field | Torn logical state; each field is consistent, the object is not | High | read the critical sections against the invariant |
| Returning a reference or iterator to guarded state | The lock protects nothing after the return | High | any accessor returning `T&` from behind a mutex |
| `condition_variable::wait` without a predicate | `wait` "may also be unblocked spuriously", so the thread proceeds on a false condition (Core Guidelines CP.42) | High | grep `wait(lk)` with no second argument |
| Double-checked locking with non-atomic flag | Data race, so UB; use a function-local `static` or `std::call_once` (Core Guidelines CP.110) | High | grep for the shape |
| Lock held across a blocking call (I/O, allocation, callback) | Convoy; p99 collapse | High | read the critical section for syscalls and user callbacks |
| `std::thread` member not joined/detached before destruction | The destructor of a joinable `std::thread` calls `std::terminate` | High | prefer `std::jthread` (C++20), whose destructor requests stop and joins; no clang-tidy check covers this |
| Detached thread outliving referenced state | Use-after-free at shutdown (Core Guidelines CP.26) | Critical | grep `.detach()` |
| `shared_ptr` control block treated as protecting the pointee | The reference count is thread-safe; the pointee is not, and neither is one `shared_ptr` object written by two threads (use `std::atomic<std::shared_ptr<T>>`, C++20) | High | any shared mutable `shared_ptr<T>` |
| Atomics with default `seq_cst` on a hot path, unjustified | On x86-64 every `seq_cst` store is an `xchg` (or `mov` + `mfence`) where a release store is a plain `mov`; loads cost the same. Figures: `cpp-hot-path-semantics.md` | Low | every `memory_order` should carry a one-line reason |
| `memory_order_relaxed` used for a publish/consume pair | Reader sees a constructed-but-uninitialized object | Critical | the publish must be release, the consume acquire |

## 6. Integer, arithmetic, and conversion

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Signed integer overflow | UB; the optimizer deletes overflow checks written after the fact | Critical | UBSan `-fsanitize=signed-integer-overflow`; use `__builtin_*_overflow` |
| Signed/unsigned comparison | `-1 < 1u` is false | High | `-Wsign-compare`; C++20 `std::cmp_less` |
| Narrowing conversion on assignment | Silent truncation | High | `-Wconversion`; brace-init rejects it |
| `size_t` subtraction going negative | Wraps to a huge value; loop runs forever | High | `-Wstrict-overflow` will not catch it; read every `a - b` on unsigned |
| Shift by a negative count or by >= the width | UB in every standard. Shifting a negative *value*: `<<` was UB and `>>` implementation-defined before C++20; since C++20 both are defined (two's complement) | High | UBSan `-fsanitize=shift` |
| Floating-point equality comparison | Fails on values that are "the same" | Medium | `-Wfloat-equal` |
| Float-to-int conversion out of range | UB | Medium | UBSan `-fsanitize=float-cast-overflow` |
| Integer division before multiplication in a scaling expression | Precision loss | Medium | read the expression order |
| `char` signedness assumed | Implementation-defined; it differs between ABIs, so code tested on one platform breaks on another | Medium | grep `char` used as a small integer; build once with `-funsigned-char` and once with `-fsigned-char` |

## 7. Expression, statement, and declaration level

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| Dependence on argument evaluation order | The order is unspecified in every standard. Before C++17 the argument evaluations were unsequenced (they could interleave, and two modifications of one object were UB); since C++17 they are indeterminately sequenced (no interleaving, order still unspecified) | High | any call with two side-effecting arguments |
| Unsequenced modification (`i = i++ + i++`, `i++ + ++i`) | UB. `i = i++` and `a[i] = i++` were UB before C++17 and are defined since C++17 (the right operand of `=` is sequenced first), but remain a defect to remove | High | `-Wsequence-point` (GCC, which still reports the C++17-defined forms), `-Wunsequenced` (Clang); no sanitizer detects it |
| Most vexing parse (`Widget w();`, `Foo f(Bar());`) | Declares a function; "object" is never constructed | Medium | `-Wvexing-parse` (GCC 16.2 and Clang 23.1; MSVC C4930); use braces |
| Missing `explicit` on a one-argument constructor or conversion operator | Surprise implicit conversions in overload resolution | Medium | clang-tidy `misc-explicit-constructor` (clang-tidy 23.1; `google-explicit-constructor` is its alias) |
| Implicit `bool` conversion from a pointer or integer | Accidental overload selection | Medium | read the overload set |
| C-style cast | Silently becomes a `reinterpret_cast` or `const_cast` | High | `-Wold-style-cast`; clang-tidy `cppcoreguidelines-pro-type-cstyle-cast` |
| `const_cast` to mutate a genuinely const object | UB | Critical | grep; every use needs a comment |
| Type punning via `reinterpret_cast` or union read | Strict-aliasing UB; GCC enables `-fstrict-aliasing` at `-O2`, `-O3` and `-Os`, so it tends to break only in optimized builds | Critical | `-Wstrict-aliasing=2` (GCC); replace with `std::bit_cast` (C++20)/`memcpy` |
| `#define` where a `constexpr`, `enum class`, or inline function works | No type, no scope (Core Guidelines ES.31) | Medium | grep `#define` with a value |
| Non-`const` global, or a function-local `static` mutated from several threads | Hidden shared state | High | grep; see `compiler-internals.md` on initialization order |
| Missing `[[nodiscard]]` on a factory or error-returning function | Result silently dropped | Low | API review |
| `using namespace std;` in a header | Changes name lookup in every includer (Core Guidelines SF.7) | Medium | grep in `.h`/`.hpp` |

## 8. Standard-library usage

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| `vector::operator[]` on an index that may exceed size | UB; silent OOB read | High | `-D_GLIBCXX_ASSERTIONS` (libstdc++) or a libc++ hardening mode; with libstdc++, ASan reports only accesses past the capacity unless `_GLIBCXX_SANITIZE_VECTOR` is defined (tested on GCC 16.2) |
| `push_back` in a loop with no `reserve` | Repeated reallocation: each one moves or copies every element and invalidates iterators (total work stays amortized linear) | Medium | read the loop |
| Erase without the erase-remove idiom (or C++20 `std::erase_if`) | Leaves the tail; "removes" nothing | High | grep `std::remove` without a following `erase` |
| `map::operator[]` used for lookup | Inserts a default-constructed value | High | grep `[` on a non-const map in a read path |
| `std::vector<bool>` used as a container of `bool` | Proxy references, no `data()`, breaks generic code | Medium | grep; use `std::vector<char>`, `std::bitset`, or `boost::dynamic_bitset` |
| `std::endl` in a loop | Flush per line, which for a file or terminal stream is a `write` system call each time (Core Guidelines SL.io.50) | Medium | grep |
| `s = s + x` in a loop, or long `+` chains | `s = s + x` copies the whole string on every pass (quadratic); a `+` chain builds a temporary per operator | Medium | prefer `+=`/`append` after `reserve`, `std::format` (C++20) or `absl::StrCat` |
| `std::move` on a `const` object | Silently copies | Medium | clang-tidy `performance-move-const-arg` |
| `find` result used without checking against `end()` | Dereferences the sentinel | High | read every `find` |
| `std::sort` with a non-strict-weak-ordering comparator | UB; can read out of bounds | Critical | `-D_GLIBCXX_DEBUG` aborts on a comparator that is not irreflexive, which catches `<=` (tested on GCC 16.2), not every violation; review `<=` comparators |
| Raw `new`/`delete` in application code | Leak on any early return or throw (Core Guidelines R.11) | High | grep; clang-tidy `cppcoreguidelines-owning-memory` |
| `memcpy`/`memset` on a non-trivially-copyable type | UB; overwrites the members' invariants | Critical | `-Wclass-memaccess` (GCC, in `-Wall`), `-Wnontrivial-memcall` (Clang 23.1) |

## 9. Build, ABI, and toolchain findings

| Defect | Failure mode | Severity | Detection |
|---|---|---|---|
| ODR violation: same class defined differently in two TUs | Ill-formed, no diagnostic required; silent miscompile | Critical | GCC `-Wodr` (on by default, reports during LTO); ASan reports ODR violations of global variables (`ASAN_OPTIONS=detect_odr_violation`, level 2 by default in current compiler-rt); the linker's duplicate-symbol error covers only non-inline functions and variables |
| STL types or exceptions crossing a stable ABI edge | Breaks on toolchain change | High | read the exported headers |
| Mixed debug/release standard library (MSVC) | Objects compiled with different `_ITERATOR_DEBUG_LEVEL` or runtime-library settings do not link (LNK2038). Across DLLs built against different CRTs the link succeeds, and memory allocated by one CRT and freed by the other corrupts the heap | Critical | build-flag audit (`/MD` against `/MDd`, `/MT` against `/MTd`) |
| `-ffast-math` on code that checks for NaN or relies on ordering | `-ffinite-math-only` lets the compiler assume no NaN or infinity, so the checks can be removed | High | grep the flags; on x86, GCC also links startup code that sets FTZ/DAZ for the whole process, except when building a shared library (`-shared`, since GCC 13); `-mno-daz-ftz` turns that off |
| Warnings disabled project-wide rather than per-file | The next real defect is invisible | High | read the build files |
| No sanitizer build in CI | Whole classes of defect never observed | High | CI config audit |

## How to weight these in the report

Rank by (probability of firing in production) × (blast radius), not by how exotic the defect is. A
`map::operator[]` in a read path that inserts on every miss is a more important finding than an
elegant argument about `std::launder`. Always state which findings the project's current tooling
*would* have caught had it been enabled - that reframes a long defect list as one missing gate,
which is the fix the team can actually action.
