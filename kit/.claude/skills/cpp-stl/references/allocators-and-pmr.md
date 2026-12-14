# Allocators and PMR

How a container's allocator affects copy, move and swap, and how to use the polymorphic memory
resources of C++17 (`<memory_resource>`) without lifetime bugs. Checked against cppreference and the
working draft on 2026-11-26. The example was compiled and run on GCC 16.2, Clang 23.1 (libstdc++ 15 and
libc++ 23) and MSVC 19.51.

## What an allocator changes

Every allocator-aware container (`vector`, `deque`, `list`, `forward_list`, the associative and
unordered containers, `basic_string`) holds a copy of an allocator and uses it for all its memory
([container.reqmts] paragraph 64). `array`, `inplace_vector` and the flat adaptors are not
allocator-aware.

The allocator is part of the container's **type**: `std::vector<int>` and
`std::vector<int, MyAlloc<int>>` are different types and do not convert to each other.

Three traits of `std::allocator_traits<A>` decide whether the allocator travels with the contents.
Each defaults to `std::false_type` when the allocator does not define it (`memory/allocator_traits`):

| Trait | When `true` | When `false` |
|---|---|---|
| `propagate_on_container_copy_assignment` | `a = b` replaces `a`'s allocator with `b`'s | `a` keeps its allocator and copies the elements |
| `propagate_on_container_move_assignment` | `a = std::move(b)` takes `b`'s allocator and storage: constant time | if the allocators are equal, storage is taken; if not, the elements are moved one by one: linear, and it may throw |
| `propagate_on_container_swap` | `swap` exchanges the allocators | the allocators are not exchanged; **`swap` is undefined behaviour unless they compare equal** |

Also from [container.reqmts] paragraph 64:

- Copy construction asks the source allocator what to use, through
  `select_on_container_copy_construction`.
- Move construction move-constructs the allocator, so the new container uses the same allocator and
  takes the storage.

With `std::allocator` none of this is visible: all its instances are equal
(`std::allocator_traits<std::allocator<T>>::is_always_equal` is `std::true_type`; the member
`allocator<T>::is_always_equal` itself is removed in the C++26 draft). It matters as soon as
allocators have state, which is the case for PMR.

## PMR in one page (C++17)

- `std::pmr::memory_resource` is an abstract base class with `allocate` and `deallocate`. A resource
  is used through a pointer.
- `std::pmr::polymorphic_allocator<T>` is one allocator type that holds a `memory_resource*`. Because
  the type is always the same, containers that use different resources have the **same type**.
- `std::pmr::vector<T>`, `std::pmr::string`, `std::pmr::map<K, V>` and the rest are aliases for the
  standard containers with `polymorphic_allocator`. `std::pmr::string` and `std::string` are still
  different types.

| Resource | Behaviour |
|---|---|
| `std::pmr::new_delete_resource()` | global `operator new` / `operator delete`; the initial default resource |
| `std::pmr::null_memory_resource()` | `allocate` always throws `std::bad_alloc`; `deallocate` has no effect |
| `std::pmr::monotonic_buffer_resource` | hands out memory from a buffer; `deallocate` does nothing; everything is released when the resource is destroyed or `release()` is called; when the buffer is exhausted it takes larger buffers from its upstream resource. Not thread-safe. `release()` does not rewind the initial buffer on MSVC 19.51 (see `.claude/skills/cpp-memory-allocators/references/pmr-and-allocator-model.md`) |
| `std::pmr::unsynchronized_pool_resource` | pools of blocks per size; frees everything on destruction. Not thread-safe |
| `std::pmr::synchronized_pool_resource` | the same, usable from several threads without external synchronisation |

`std::pmr::get_default_resource()` returns the resource used when none is given; it is
`new_delete_resource()` until `std::pmr::set_default_resource` changes it. A default-constructed
`polymorphic_allocator`, and a `monotonic_buffer_resource` constructed without an upstream, use the
default resource current at that moment.

## The rules that cause bugs

1. **The resource must outlive every container and every element that allocates from it**, and the
   buffer given to a `monotonic_buffer_resource` must outlive the resource. Nothing checks this.
   Declare them in that order in one scope: buffer, resource, containers. Destruction then runs in
   the safe order.
2. **Do not return or store a `pmr` container whose resource is local.** Moving the container moves
   the pointer to the resource with it.
3. **A copy does not inherit the resource.**
   `polymorphic_allocator::select_on_container_copy_construction` returns a default-constructed
   allocator, so `auto copy = original;` allocates from the default resource
   ([mem.poly.allocator.mem]). To copy into a particular resource, pass it:
   `std::pmr::vector<T> copy(original, &resource);`.
4. **`polymorphic_allocator` does not propagate on copy assignment, move assignment or swap**
   (`memory/polymorphic_allocator`). Therefore:
   - `a = std::move(b)` with different resources moves element by element and can throw;
   - `swap(a, b)` with different resources is undefined behaviour;
   - assigning never changes which resource a container uses. It is fixed at construction.
5. **Elements get the container's resource only if they are allocator-aware and constructed through
   the container.** `polymorphic_allocator::construct` passes the allocator on (uses-allocator
   construction), so a `std::pmr::vector<std::pmr::string>` puts the strings' characters in the same
   resource. A `std::pmr::vector<std::string>` does not: its strings use `std::allocator`.
6. **A `monotonic_buffer_resource` never reuses freed memory.** A container that grows and shrinks
   repeatedly inside one keeps consuming it. It fits "build, use, discard together".
7. **`monotonic_buffer_resource` and `unsynchronized_pool_resource` are not thread-safe.** Give each
   thread its own, or use `synchronized_pool_resource`.
8. **To cap memory, chain to `null_memory_resource()`**: a monotonic resource whose upstream is the
   null resource throws `std::bad_alloc` when its buffer is exhausted and never touches the heap.
9. **Do not change the default resource in library code.** It is one pointer for the whole program,
   and objects created earlier keep the resource they captured.

Whether an arena makes a program quicker depends on the allocation pattern; the cppreference page for
`monotonic_buffer_resource` shows one measurement in which it helps. Measure your own case.

```cpp
// C++17
#include <array>
#include <cassert>
#include <cstddef>
#include <memory_resource>
#include <new>
#include <string>
#include <utility>
#include <vector>

int main() {
    // Declared in the order: buffer, resource, containers. Destroyed in the reverse order.
    std::array<std::byte, 4096> buffer;
    std::pmr::monotonic_buffer_resource arena(buffer.data(), buffer.size(), std::pmr::null_memory_resource());

    std::pmr::vector<std::pmr::string> names(&arena);
    names.emplace_back("a string long enough to need an allocation of its own");
    assert(names.get_allocator().resource() == &arena);
    assert(names.front().get_allocator().resource() == &arena);   // the element uses the vector's resource

    // A plain copy does not inherit the resource: it uses the default resource.
    const std::pmr::vector<std::pmr::string> copy = names;
    assert(copy.get_allocator().resource() == std::pmr::get_default_resource());

    // Name the resource to copy into it.
    const std::pmr::vector<std::pmr::string> in_arena(names, &arena);
    assert(in_arena.get_allocator().resource() == &arena);

    // Move construction keeps the resource and takes the storage.
    const std::pmr::vector<std::pmr::string> moved = std::move(names);
    assert(moved.get_allocator().resource() == &arena && moved.size() == 1);

    // The upstream is the null resource, so an allocation that does not fit throws.
    bool exhausted = false;
    try {
        std::pmr::vector<int> big(&arena);
        big.resize(100000);
    } catch (const std::bad_alloc&) {
        exhausted = true;
    }
    assert(exhausted);
}
```

## Library support

Polymorphic memory resources: libstdc++ 9.1, libc++ 16, MSVC 19.13 (cppreference
`compiler_support/17`). The example compiles on all four configurations tested.

## Writing your own allocator

It is rarely needed now that `memory_resource` exists: derive from `std::pmr::memory_resource` and
override `do_allocate`, `do_deallocate` and `do_is_equal`. That keeps the container types unchanged.
A classic allocator type must meet the Allocator requirements, and `std::allocator_traits` supplies
the optional members (C++11).

## Sources

Retrieved 2026-11-26.

- cppreference, under `https://en.cppreference.com/w/cpp/memory/`: `allocator_traits`,
  `memory_resource`, `polymorphic_allocator`, `polymorphic_allocator/polymorphic_allocator`,
  `polymorphic_allocator/select_on_container_copy_construction`, `monotonic_buffer_resource`,
  `monotonic_buffer_resource/monotonic_buffer_resource`, `monotonic_buffer_resource/release`,
  `unsynchronized_pool_resource`, `synchronized_pool_resource`, `get_default_resource`,
  `set_default_resource`, `new_delete_resource`, `null_memory_resource`; `compiler_support/17`.
- Working draft, `https://eel.is/c++draft/`: `container.reqmts` (paragraphs 64 and 65),
  `container.alloc.reqmts`, `mem.poly.allocator.class.general`, `mem.poly.allocator.mem`,
  `mem.res.monotonic.buffer.general`, `mem.res.monotonic.buffer.mem`, `flat.map.overview`.
