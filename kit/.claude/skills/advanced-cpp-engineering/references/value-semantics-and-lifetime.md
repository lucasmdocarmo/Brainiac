# Value Semantics, Move, and Object Lifetime

The rules in this file decide whether a program copies, moves, or elides; whether an object exists
at the moment you touch it; and whether the optimizer is allowed to delete your code. They are the
substrate under every "make this faster" and most "why is this wrong".

## Value categories (the taxonomy everything else references)

Every expression has a type and a value category. Three primaries, two composites:

| Category | Has identity | Can be moved from | Examples |
|---|---|---|---|
| **lvalue** | yes | no | named variable, `*p`, `a[i]`, function call returning `T&` |
| **xvalue** | yes | yes | `std::move(x)`, function call returning `T&&`, `a[i]` on an rvalue array |
| **prvalue** | no (not yet an object) | yes | `42`, `T{}`, function call returning `T` by value |

`glvalue` = lvalue + xvalue (has identity). `rvalue` = xvalue + prvalue (movable).

The C++17 model matters: **a prvalue is not an object**. It is an initializer for one, and the
object is created only when the prvalue is *materialized* into a glvalue. This is why guaranteed
copy elision is not an optimization but a rule - `T x = T{T{}};` constructs exactly one `T` even if
`T` has no copy or move constructor at all.

## Move semantics, exactly

- `std::move` moves nothing. It is an unconditional cast to `T&&`, which changes overload
  resolution. `std::forward<T>` is a *conditional* cast that preserves the caller's category.
- **Reference collapsing** is the whole mechanism behind forwarding: `& &` → `&`, `& &&` → `&`,
  `&& &` → `&`, `&& &&` → `&&`. Any `&` in the pair wins.
- A **forwarding reference** is `T&&` where `T` is a template parameter *deduced by that same
  function template*, or `auto&&`. It is not `std::vector<T>&&`, not `const T&&`, and not `T&&` on
  a member function of a class template where `T` is the class's parameter - those are plain rvalue
  references and `std::forward` on them is a bug waiting for an lvalue argument.
- **Moved-from state** is "valid but unspecified" for standard types: you may destroy or assign,
  not read and expect a value. Two guarantees are stronger and worth knowing: a moved-from
  `unique_ptr` is null, a moved-from `shared_ptr` is empty. `std::string` and `std::vector` are
  *not* guaranteed empty even though every implementation does that for the non-SSO case.
- **Self-move** (`x = std::move(x)`) leaves standard containers valid but unspecified. Your own
  move assignment must not corrupt on self-move; the `std::exchange` form below is immune. The two
  functions are members of a class `Buffer` that owns `data_` and `size_` and has a `noexcept`
  member `swap`:

```cpp
Buffer(Buffer&& other) noexcept
  : data_(std::exchange(other.data_, nullptr)),
    size_(std::exchange(other.size_, 0)) {}

Buffer& operator=(Buffer&& other) noexcept {   // no self-check needed with swap-based release
  Buffer tmp(std::move(other));
  swap(tmp);                                    // tmp's destructor releases the old resource
  return *this;
}
```

### `noexcept` on move is a performance contract, not decoration

`std::vector` reallocation moves elements only when that cannot break the strong guarantee (the
`std::move_if_noexcept` rule). If your move constructor is not `noexcept` and the type is
copy-constructible, **every growth copies instead of moving** - silently, with no diagnostic. The
same rule governs every `std::vector` operation that reallocates: `reserve`, `resize`,
`push_back`/`emplace_back`, `insert`, `shrink_to_fit`. (Swapping two containers is unaffected: it
exchanges the buffers and touches no element.) Mark move constructor and move assignment `noexcept`
or accept that your type degrades to copy semantics in the container that matters most.

Verify, never assume: `static_assert(std::is_nothrow_move_constructible_v<T>);`

## Special member functions: generation rules

Declaring one member suppresses others (rules since C++11). The table is the part people get wrong.
In a column for the operation you declared yourself, the entry describes the *other* operation of
that pair:

| You declare | Copy ctor | Copy assign | Move ctor | Move assign | Destructor |
|---|---|---|---|---|---|
| nothing | implicit | implicit | implicit | implicit | implicit |
| any destructor | implicit (deprecated) | implicit (deprecated) | **not generated** | **not generated** | yours |
| any copy op | implicit (deprecated) | implicit (deprecated) | **not generated** | **not generated** | implicit |
| any move op | **deleted** | **deleted** | **not generated** | **not generated** | implicit |

The practical consequence: adding a destructor (a logging line, a `~Foo() = default` for a
forward-declared PIMPL) silently turns a movable type into a copy-only type (or, when a member is
not copyable, into a type that can be neither copied nor moved). Every hot path that moved it now
copies. `std::is_move_constructible_v<T>` does not detect this: it stays true for a copy-only type,
because the copy constructor accepts rvalues.

**Rule of zero** is the default: a class that owns nothing declares none of the six and gets all of
them correct for free. **Rule of five** applies only to types that directly own a resource, and
those should be rare and small - one per resource kind, wrapped once, used everywhere. If you are
writing rule-of-five code in a business class, the resource is in the wrong place.

**Deducing this** (C++23, explicit object parameter) collapses the const/non-const/`&`/`&&`
quadruplication that ref-qualified accessors otherwise require, and gives CRTP without CRTP:

```cpp
// C++23
#include <string>
#include <utility>

struct Widget {
  template <class Self>
  auto&& value(this Self&& self) { return std::forward<Self>(self).value_; }  // one function, four overloads
  std::string value_;
};
```

## Copy elision and the `return std::move` trap

- **Mandatory (C++17)**: initializing from a prvalue of the same type. `return T{...};` never
  copies or moves.
- **Optional (NRVO)**: returning a named local of the return type. The standard permits it when
  the operand is the name of a non-volatile automatic object, not a function parameter, of the
  return type (ignoring cv-qualification). It is never required; whether a compiler does it when
  different locals are returned on different paths is its own choice.
- `return std::move(local);` **defeats NRVO** - the expression is now an xvalue, not a name, so the
  compiler must call the move constructor. Write `return local;`. GCC 16.2 and Clang 23.1 report it
  under `-Wall` as `-Wpessimizing-move`.
- Returning a by-value *parameter* is the exception: NRVO is impossible there, and the language
  already treats it as an rvalue (implicit move), so `return param;` moves without help.
- Implicit move changed with each standard. C++11: `return local;` and `throw local;` try the move
  constructor first. C++20 (P1825): also a local or parameter declared as an rvalue reference,
  `throw` of a function parameter, and any constructor that accepts the rvalue, not only a move
  constructor of the exact type (so returning a local as its base class moves). C++23 (P2266): the
  operand is simply an xvalue and there is no second overload resolution as an lvalue.

## Object lifetime, and what "exists" means

- A non-trivial object's lifetime begins when its constructor completes and ends when its
  destructor begins. Touching it outside that window is UB even though the bytes are right there.
- **Implicit-lifetime types** (C++20, P0593): scalars, arrays, aggregates whose destructor is not
  user-provided, and classes with at least one trivial eligible constructor and a trivial,
  non-deleted destructor. Objects of these types are created implicitly by operations like
  `malloc`, `operator new`, `memcpy`/`memmove`, `std::bit_cast`, and by starting the lifetime of an
  array of `unsigned char` or `std::byte`. Other class types are not - a `memcpy` into a buffer
  does not give you a live object of such a type, however correct the bytes look.
- **`std::start_lifetime_as<T>(p)`** (C++23) is the sanctioned way to say "these bytes, from a
  mapped file / DMA region / network buffer, are now a `T`" for implicit-lifetime `T`. Before
  C++23 the portable spelling was `memcpy` into a real object. Library support on 2026-11-26:
  libstdc++ 16 and MSVC 19.51 provide it (compiled); Clang 23.1 does not, with either standard
  library.
- **`std::launder`** (C++17) is for a much narrower case: you reused storage via placement `new`
  and the old pointer, reference or name does not automatically refer to the *new* object. In C++17
  that included every class with `const` or reference members. Since C++20 (resolution of
  national-body comment RU007) such members no longer matter; in C++20 and C++23 `launder` is still
  needed when the old object was a `const` complete object, when either object is a
  potentially-overlapping subobject (a base-class subobject or a `[[no_unique_address]]` member),
  or when the new object has a different type (an object built inside an `unsigned char`/`std::byte`
  array and reached through the array's address). The C++26 draft rewrites these conditions in
  terms of "corresponding direct subobjects"; check [basic.life] for the standard you build with. If you cannot name that reason, you do not need
  `launder`, and `launder` is not a fix for aliasing violations.
- **`std::bit_cast`** (C++20) is the correct type pun: both types trivially copyable, sizes equal,
  usable in constant expressions (not for types that contain pointers, references or unions).
  Reading an object through a glvalue of an unrelated type obtained with `reinterpret_cast` is a
  strict-aliasing violation (`char`, `unsigned char` and `std::byte` are the exceptions); a `union`
  read of a non-active member is UB in C++, except through a common initial sequence of
  standard-layout structs (C permits the read, which is why the trick has a folklore of working).
- **Lifetime extension** binds a temporary's life to a `const T&` or `T&&` that binds it directly.
  It does *not* extend through a function return or through a constructor parameter: a `const T&`
  parameter stored in a reference data member dangles when the full-expression that created the
  object ends. Binding a reference member *directly* to a temporary in a member-init list is
  ill-formed (CWG 1696); tested 2026-11-26, Clang 23.1 rejects it, GCC 16.2 only warns (`-Wextra`),
  and MSVC 19.51 accepts it silently, leaving a dangling reference. Before C++23, temporaries
  inside a range-`for` range expression were not extended either (P2718 fixed that; GCC 15,
  Clang 19, MSVC 19.51).
- **Dangling views** are the modern form of the dangling pointer: `std::string_view sv = f();`
  where `f` returns `std::string`, a `span` outliving its `vector`, a lambda capturing `[&]` stored
  in a member. The generalizable rule: never store a view whose owner you do not outlive.

## Layout, alignment, and the bytes the compiler chose

- `alignas`/`alignof` set and query alignment; over-aligned types get the aligned `operator new`
  overloads automatically since C++17.
- `[[no_unique_address]]` (C++20) gives empty-base-optimization benefits to *members*, which is how
  a stateless allocator or comparator stops costing a byte plus padding. MSVC 19.51 accepts the
  standard spelling without a diagnostic and ignores it (measured: the member still takes space);
  the spelling that works there is `[[msvc::no_unique_address]]`.
- Padding bytes hold unspecified values. Only zero-initialization of the whole object sets them to
  zero bits ([dcl.init.general]): objects of static or thread storage duration, and
  value-initialization of a class whose default constructor is not user-provided (`T t = T();`, or
  `T t{};` when `T` is not an aggregate). `T t{};` on an aggregate is aggregate initialization
  ([dcl.init.list]): each member gets its default member initializer or is value-initialized, and
  nothing is said about the padding. Member-wise initialization does
  not clear padding either, and a later copy or assignment need not preserve it. Sending a struct over a wire or
  hashing it byte-wise leaks or misbehaves; memcmp of two "equal" structs can differ.
- `std::hardware_destructive_interference_size` (C++17) is the portable name for the false-sharing
  stride, but GCC derives it from `-mtune` and warns (`-Winterference-size`) when a header depends
  on it, because the value then becomes an ABI commitment. In practice use an explicit constant for
  the target and state the assumption: GCC 16.2 reports 64 for x86-64 (measured); look up the
  cache-line size of any other target instead of assuming it.
- Layout tooling beats reasoning: `pahole` (or `clang -Xclang -fdump-record-layouts`) prints the
  real offsets and holes.

## Review questions

- Is every move constructor and move assignment `noexcept`, and is that asserted?
- Does any class declare a destructor without needing one, thereby suppressing its moves?
- Does any type own a resource *and* other members - can the resource be extracted into its own
  rule-of-five wrapper so this class returns to rule of zero?
- Does any `return std::move(x)` defeat NRVO?
- Does any view, span, `string_view`, reference member, or captured reference outlive its owner?
- Is any type punning done with `reinterpret_cast` or a union read rather than `bit_cast`/`memcpy`?
