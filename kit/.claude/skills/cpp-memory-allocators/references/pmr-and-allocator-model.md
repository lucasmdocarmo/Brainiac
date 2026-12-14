# `std::pmr` and the allocator model

How the standard library lets a container take its memory from somewhere else: the allocator model of
C++11, the polymorphic memory resources of C++17 built on it, `std::allocate_shared`, and the size
feedback of C++23. The short rules for PMR lifetime are also in
`.claude/skills/cpp-stl/references/allocators-and-pmr.md`; this file goes further and adds what was
found by running the code on three standard libraries.

Checked on 2026-11-26 against cppreference and the working draft. The three programs were compiled and
run on GCC 16.2 (libstdc++ 16), Clang 23.1 (libstdc++ 15 and libc++ 23) and MSVC 19.51, and under ASan
and UBSan on GCC and Clang.

## 1. The allocator model (C++11)

A container never calls its allocator directly. It goes through `std::allocator_traits<A>`, which
supplies a default for everything the allocator does not define. A conforming allocator therefore
needs only:

- `value_type`;
- `allocate(n)`, returning storage for `n` objects, and `deallocate(p, n)`, where `n` is the value
  that was passed to `allocate` (or, with `allocate_at_least`, any value from the requested count to
  the returned one);
- a converting constructor from the same template with another `value_type`, because containers
  rebind: a `std::list<T, A<T>>` allocates nodes, not `T`;
- `==` (and `!=` before C++20), true exactly when storage from one can be freed through the other.

What the traits fill in (cppreference `memory/allocator_traits`):

| Member | Default when the allocator does not define it |
|---|---|
| `pointer`, `const_pointer`, `size_type`, `difference_type` | `value_type*`, and the types derived from it |
| `rebind_alloc<U>` | `A<U, Args...>` when `A` is a template `A<T, Args...>` |
| `construct(a, p, args...)` | `std::construct_at(p, args...)` (C++20; placement new before) |
| `destroy(a, p)` | `std::destroy_at(p)` |
| `max_size(a)` | `numeric_limits<size_type>::max() / sizeof(value_type)` |
| `select_on_container_copy_construction(a)` | a copy of `a` |
| `propagate_on_container_copy_assignment`, `..._move_assignment`, `..._swap` | `std::false_type` |
| `is_always_equal` (C++17) | `std::is_empty<A>` |
| `allocate_at_least(a, n)` (C++23) | `{a.allocate(n), n}` |

Since C++23 a program may not specialise `allocator_traits` (P2652R2): customise the allocator, not the
traits.

**The three propagation traits decide the cost and the validity of assignment and swap.** With a
stateful allocator and the defaults (`false`):

- `a = std::move(b)` takes `b`'s storage only if the allocators are equal. If they are not, it moves
  the elements one by one: linear time, and it may throw.
- `swap(a, b)` with unequal allocators is undefined behaviour.
- `a = b` keeps `a`'s allocator.

Setting `propagate_on_container_move_assignment` and `propagate_on_container_swap` to `true` makes the
allocator travel with the storage, so both operations stay constant-time. That is the right choice for
an allocator that is a cheap handle to a buffer, as in the example. It is the wrong choice when the
container must stay in the arena it was created in; that is why `polymorphic_allocator` does not
propagate.

**Passing the allocator down to the elements** is not automatic in the C++11 model. A
`std::vector<std::basic_string<char, std::char_traits<char>, A<char>>, A<...>>` gives the strings a
default-constructed allocator unless the outer allocator is wrapped in
`std::scoped_allocator_adaptor`. `polymorphic_allocator` does it by itself (section 2).

A minimal allocator, the traits it gets, a node container rebinding it, `allocate_shared`, and move
assignment with a propagating allocator:

```cpp
// C++17
// A minimal allocator in the C++11 model: a value_type, allocate, deallocate, a converting
// constructor and equality. std::allocator_traits supplies everything else.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <list>
#include <memory>
#include <new>
#include <type_traits>
#include <vector>

// The storage the allocator hands out: a fixed buffer and a bump offset.
class BumpBuffer {
public:
    BumpBuffer(std::byte* first, std::size_t bytes) noexcept : first_(first), bytes_(bytes) {}
    BumpBuffer(const BumpBuffer&) = delete;
    BumpBuffer& operator=(const BumpBuffer&) = delete;

    [[nodiscard]] void* allocate(std::size_t bytes, std::size_t alignment) {
        void* candidate = first_ + used_;
        std::size_t space = bytes_ - used_;
        if (std::align(alignment, bytes, candidate, space) == nullptr) {
            throw std::bad_alloc{};
        }
        used_ = bytes_ - space + bytes;
        return candidate;
    }
    [[nodiscard]] bool owns(const void* pointer) const noexcept {
        const auto address = reinterpret_cast<std::uintptr_t>(pointer);
        const auto first = reinterpret_cast<std::uintptr_t>(first_);
        return address >= first && address - first < bytes_;
    }
    [[nodiscard]] std::size_t used() const noexcept { return used_; }

private:
    std::byte* first_;
    std::size_t bytes_;
    std::size_t used_ = 0;
};

template <class T>
class BumpAllocator {
public:
    using value_type = T;

    // The allocator moves with the storage on move assignment and swap, so those stay
    // constant-time and non-throwing even when two containers use different buffers.
    using propagate_on_container_move_assignment = std::true_type;
    using propagate_on_container_swap = std::true_type;

    explicit BumpAllocator(BumpBuffer& buffer) noexcept : buffer_(&buffer) {}
    template <class U>
    BumpAllocator(const BumpAllocator<U>& other) noexcept : buffer_(other.buffer()) {}   // rebinding

    [[nodiscard]] T* allocate(std::size_t count) {
        if (count > std::numeric_limits<std::size_t>::max() / sizeof(T)) {
            throw std::bad_array_new_length{};
        }
        return static_cast<T*>(buffer_->allocate(count * sizeof(T), alignof(T)));
    }
    void deallocate(T*, std::size_t) noexcept {}   // a bump buffer frees nothing one by one

    [[nodiscard]] BumpBuffer* buffer() const noexcept { return buffer_; }

private:
    BumpBuffer* buffer_;
};

// Two allocators are equal when storage from one can be freed through the other.
template <class T, class U>
bool operator==(const BumpAllocator<T>& left, const BumpAllocator<U>& right) noexcept {
    return left.buffer() == right.buffer();
}
template <class T, class U>
bool operator!=(const BumpAllocator<T>& left, const BumpAllocator<U>& right) noexcept {
    return !(left == right);
}

struct Session {
    std::uint64_t id;
    double balance;
};

int main() {
    alignas(std::max_align_t) std::byte storage[8192];
    BumpBuffer buffer(storage, sizeof(storage));
    const BumpAllocator<int> allocator(buffer);

    // What the traits filled in.
    using Traits = std::allocator_traits<BumpAllocator<int>>;
    static_assert(std::is_same_v<Traits::pointer, int*>);
    static_assert(std::is_same_v<Traits::rebind_alloc<double>, BumpAllocator<double>>);
    static_assert(!Traits::is_always_equal::value);                         // it has state
    static_assert(Traits::propagate_on_container_move_assignment::value);
    static_assert(!Traits::propagate_on_container_copy_assignment::value);  // the default

    std::vector<int, BumpAllocator<int>> numbers(allocator);
    numbers.assign({1, 2, 3, 4});
    assert(buffer.owns(numbers.data()));

    // A node container rebinds the allocator to its node type through the converting constructor.
    std::list<int, BumpAllocator<int>> chain(allocator);
    chain.push_back(5);
    assert(buffer.owns(&chain.front()));

    // allocate_shared: the object and the control block share one allocation, taken from the
    // allocator, which is also stored in the control block to free it later.
    const std::size_t before = buffer.used();
    const std::shared_ptr<Session> session = std::allocate_shared<Session>(BumpAllocator<Session>(buffer), Session{7, 12.5});
    assert(buffer.owns(session.get()) && buffer.used() > before && session->id == 7);

    // Move assignment between containers on different buffers: the allocator propagates, so
    // the storage is taken over and no element is moved.
    alignas(std::max_align_t) std::byte other_storage[1024];
    BumpBuffer other_buffer(other_storage, sizeof(other_storage));
    std::vector<int, BumpAllocator<int>> target{BumpAllocator<int>(other_buffer)};
    const int* const data = numbers.data();
    target = std::move(numbers);
    assert(target.data() == data && target.get_allocator().buffer() == &buffer);
}
```

**`std::allocate_shared<T>(alloc, args...)`** (C++11) is `make_shared` with your allocator. It
normally makes one allocation that holds the object and the control block (the standard recommends
this and does not require it; libstdc++, libc++ and MSVC do it). A copy of the allocator is kept in
the control block and frees the block when the last `shared_ptr` **and** the last `weak_ptr` are
gone: a long-lived `weak_ptr` keeps the whole block, object storage included, allocated. It takes no
custom deleter. Array forms exist since C++20. In a design where shared ownership is unavoidable, this
is how the control block is kept off the global heap.

## 2. Polymorphic memory resources (C++17, `<memory_resource>`)

The classic model puts the allocator in the container's type. PMR moves the choice to run time:

- `std::pmr::memory_resource` is an abstract class. Its public `allocate(bytes, alignment)`,
  `deallocate(p, bytes, alignment)` and `is_equal(other)` call the private virtual `do_allocate`,
  `do_deallocate` and `do_is_equal`. The alignment defaults to `alignof(std::max_align_t)` and must be
  honoured (LWG 2843). `deallocate` receives the same `bytes` and `alignment` as the allocation, so a
  resource needs no per-block header.
- `std::pmr::polymorphic_allocator<T>` is one allocator type holding a `memory_resource*`.
  `std::pmr::vector<T>` is `std::vector<T, std::pmr::polymorphic_allocator<T>>`, and likewise for the
  other containers and `std::pmr::string`.

Consequences to know before using it:

- **One more pointer per container.** Measured: `sizeof(std::pmr::vector<int>)` is 32 where
  `sizeof(std::vector<int>)` is 24, on all three libraries; `std::pmr::string` is 40 against 32 on
  libstdc++ and MSVC, 32 against 24 on libc++.
- **An indirect call per allocation and deallocation.** The compiler can devirtualise it only when it
  sees the dynamic type of the resource. The call is paid when the container allocates, not when its
  elements are read or written; a container that was `reserve`d does not pay it again. Whether it
  matters is a measurement: compare the same workload with the resource and with `std::allocator`
  under `perf stat`.
- **`std::pmr::string` and `std::string` are different types.** A function taking
  `const std::string&` does not accept a `pmr::string`; take `std::string_view`. Converting between
  them copies the characters. `std::to_string`, `operator+` on `std::string` and `std::format` return
  `std::string`: mixing them into PMR code brings the global heap back.
- **Elements get the container's resource** when they are allocator-aware and are constructed by the
  container: `polymorphic_allocator::construct` performs uses-allocator construction and passes
  itself down (also into `std::pair` members). A `std::pmr::vector<std::pmr::string>` keeps
  everything in one resource. A `std::pmr::vector<std::string>` does not.
- **No propagation.** `select_on_container_copy_construction` returns a default-constructed
  allocator, so a copy uses the default resource; assignment and swap never change a container's
  resource; move assignment between different resources moves element by element and can throw; swap
  between different resources is undefined behaviour.
- **Lifetime.** The resource must outlive every container and element using it, and a buffer must
  outlive the resource built on it. Declare buffer, resource, containers, in that order.

### The standard resources

| Resource | Allocate | Deallocate | Thread-safe | Use |
|---|---|---|---|---|
| `new_delete_resource()` | `::operator new` | `::operator delete` | yes | the initial default resource; the usual end of a chain |
| `null_memory_resource()` | throws `std::bad_alloc` | nothing | yes | upstream of an arena that must never touch the heap |
| `monotonic_buffer_resource` | bumps a pointer in the current buffer; takes a larger buffer from upstream when it is full | nothing | no | build, use, drop everything together |
| `unsynchronized_pool_resource` | from a pool of equal-sized blocks chosen by size; pools refill from upstream in chunks | returns the block to its pool | no | churn of small objects on one thread |
| `synchronized_pool_resource` | the same | the same | yes | the same, shared between threads |

**`monotonic_buffer_resource`.**

- Buffers obtained from upstream grow geometrically; the factor is implementation-defined. With an
  initial buffer of `N` bytes the next request upstream is larger than `N`.
- `deallocate` is a no-op, so memory freed by a container is not reused. A `vector` that grows from
  1 to 1024 elements leaves all its earlier buffers behind: `reserve` first. A container that
  erases and inserts for a long time grows without bound: give it a pool.
- Destroying the resource, or calling `release()`, returns to upstream everything that came from
  upstream, whether or not the blocks were deallocated. No destructor of any object is run.
- **`release()` and the initial buffer: do not rely on it.** LWG 3120 requires `release()` to make
  the initial buffer usable again from its start. libstdc++ 16 and libc++ 23 do. MSVC's library does
  not: when nothing was taken from upstream, its `release()` returns without rewinding, so the
  buffer fills up over successive requests and the resource then goes upstream (source:
  `stl/inc/memory_resource`; confirmed by running on 19.51). The portable form is to construct a
  new `monotonic_buffer_resource` over the same buffer for each request, as the example does.
  Construction stores a few pointers.
- libc++ hands out addresses from the end of a buffer towards its start, libstdc++ and MSVC from the
  start (measured). Do not assume that consecutive allocations have increasing addresses.

**The pool resources.**

- Each pool serves one block size; a request goes to the pool with the smallest blocks that fit.
  A request above the largest block size goes straight to upstream.
- `std::pmr::pool_options{max_blocks_per_chunk, largest_required_pool_block}` tunes both limits.
  Zero means the implementation's default, and the implementation may choose other values than the
  ones asked for; `options()` returns what is in effect. Measured defaults:
  `largest_required_pool_block` is 4096 bytes on libstdc++ 16 and 1 MiB on libc++ 23. On libstdc++ a
  request above 4096 bytes therefore reaches upstream every time unless the option is raised.
- Freed blocks return to their pool and are reused, but chunks are returned to upstream only by
  `release()` or destruction. A pool that once held a million nodes keeps that memory.
- `synchronized_pool_resource` may keep thread-specific pools to reduce locking; the standard does
  not require it. If each thread can have its own `unsynchronized_pool_resource`, that removes the
  question. A block allocated from one unsynchronized pool must be deallocated on the same thread,
  or under the caller's own lock.

**Chaining.** Every resource except the two global ones takes an upstream. Common chains:

- stack or start-up buffer -> `monotonic_buffer_resource` -> `null_memory_resource()`: a hard cap,
  exhaustion throws `std::bad_alloc` instead of silently using the heap;
- `unsynchronized_pool_resource` -> `monotonic_buffer_resource` over a large region: the pool
  recycles blocks, the monotonic resource provides the chunks without a system call;
- anything -> a counting resource -> `new_delete_resource()` in tests, to assert how often the
  heap is reached.

**The default resource.** `std::pmr::get_default_resource()` is what a `polymorphic_allocator`
constructed without a resource uses, and what a `monotonic_buffer_resource` constructed without an
upstream uses. `set_default_resource` changes it for the whole program and returns the previous value;
objects created earlier keep what they captured. Do not change it in library code. In a test,
setting it to `null_memory_resource()` turns every forgotten resource argument into an exception, as
the example shows.

**`polymorphic_allocator<>` as a handle (C++20).** The default template argument is `std::byte`, and
the members `allocate_bytes`, `allocate_object<U>`, `new_object<U>(args...)` and `delete_object(p)`
allocate and construct without rebinding. A class that stores a `std::pmr::polymorphic_allocator<>`
member and exposes `using allocator_type = std::pmr::polymorphic_allocator<>;` takes part in
uses-allocator construction, so containers pass their resource to it.

The example: a counting resource, one arena per request over a reused buffer, a pool for churn, the
null default resource as a test guard, and `polymorphic_allocator<>`.

```cpp
// C++20
// A request-scoped arena built from the standard resources, with a counting resource
// upstream that proves the steady state never reaches the heap.
#include <array>
#include <cassert>
#include <cstddef>
#include <list>
#include <memory_resource>
#include <new>
#include <string>
#include <vector>

// Forwards to another resource and counts the calls. Put it upstream of an arena or a pool
// in a test to see what leaks through.
class CountingResource final : public std::pmr::memory_resource {
public:
    explicit CountingResource(std::pmr::memory_resource* upstream = std::pmr::new_delete_resource()) noexcept
        : upstream_(upstream) {}
    [[nodiscard]] std::size_t allocations() const noexcept { return allocations_; }
    [[nodiscard]] std::size_t live_bytes() const noexcept { return live_bytes_; }

private:
    void* do_allocate(std::size_t bytes, std::size_t alignment) override {
        void* const pointer = upstream_->allocate(bytes, alignment);
        ++allocations_;
        live_bytes_ += bytes;
        return pointer;
    }
    void do_deallocate(void* pointer, std::size_t bytes, std::size_t alignment) override {
        upstream_->deallocate(pointer, bytes, alignment);
        live_bytes_ -= bytes;
    }
    bool do_is_equal(const std::pmr::memory_resource& other) const noexcept override { return this == &other; }

    std::pmr::memory_resource* upstream_;
    std::size_t allocations_ = 0;
    std::size_t live_bytes_ = 0;
};

struct Fill {
    int quantity;
    double price;
};

// One request: everything it allocates comes from `memory` and dies with it.
std::size_t handle_request(int id, std::pmr::memory_resource* memory) {
    std::pmr::vector<std::pmr::string> tags(memory);
    tags.reserve(8);
    for (int i = 0; i < 8; ++i) {
        tags.emplace_back("a tag that is too long for the small-string buffer #");
        tags.back() += std::to_string(id + i);   // to_string returns a std::string: see the text
    }
    std::pmr::list<Fill> fills(memory);
    for (int i = 0; i < 32; ++i) {
        fills.push_back(Fill{i, 100.0 + i});
    }
    return tags.size() + fills.size();
}

int main() {
    CountingResource heap;

    // 1. The arena: a buffer that lives as long as the worker, and one monotonic resource per
    //    request over it, with the counting resource upstream. Constructing the resource is a
    //    few pointer stores; destroying it returns to upstream only what came from upstream.
    std::array<std::byte, 16 * 1024> buffer;
    for (int request = 0; request < 1000; ++request) {
        std::pmr::monotonic_buffer_resource arena(buffer.data(), buffer.size(), &heap);
        const std::size_t made = handle_request(request, &arena);
        assert(made == 40);
    }
    assert(heap.allocations() == 0);   // 16 KiB was enough: the heap was never touched

    // 2. A pool for churn. A monotonic resource never reuses what is freed, so a container
    //    that erases and inserts for a long time needs a pool between it and the arena.
    {
        std::pmr::unsynchronized_pool_resource pool(std::pmr::pool_options{0, 256}, &heap);
        std::pmr::list<Fill> book(&pool);
        for (int round = 0; round < 1000; ++round) {
            for (int i = 0; i < 100; ++i) { book.push_back(Fill{i, 1.0}); }
            for (int i = 0; i < 100; ++i) { book.pop_front(); }
        }
        // 100000 nodes were allocated and freed. The pool asked upstream for a few chunks only.
        assert(heap.allocations() > 0 && heap.allocations() < 100);
    }
    assert(heap.live_bytes() == 0);   // the pool returned its chunks when it was destroyed

    // 3. A test guard: with the null resource as the default, any pmr object that was not
    //    given a resource throws on its first allocation.
    std::pmr::memory_resource* const previous = std::pmr::set_default_resource(std::pmr::null_memory_resource());
    bool caught = false;
    try {
        std::pmr::string forgotten;                 // no resource passed: uses the default
        forgotten.assign(100, 'x');
    } catch (const std::bad_alloc&) {
        caught = true;
    }
    std::pmr::set_default_resource(previous);
    assert(caught);

    // 4. polymorphic_allocator<> as a plain allocation handle (C++20).
    std::pmr::monotonic_buffer_resource arena(buffer.data(), buffer.size(), &heap);
    std::pmr::polymorphic_allocator<> allocator(&arena);
    Fill* const fill = allocator.new_object<Fill>(Fill{5, 99.5});
    assert(fill->quantity == 5);
    allocator.delete_object(fill);   // runs the destructor; the monotonic resource ignores the deallocation
}
```

Writing your own `memory_resource` is three overrides. A complete size-class resource is in
`references/writing-allocators.md`, section 4.

## 3. Size feedback: `allocate_at_least` (C++23)

Size-class allocators round a request up. Before C++23 the container could not know: a `vector` asking
for 400 bytes got a 512-byte block and used 400. `std::allocator_traits<A>::allocate_at_least(a, n)`
returns `std::allocation_result<pointer, size_type>{ptr, count}` with `count >= n`. It calls
`a.allocate_at_least(n)` when the allocator has it and falls back to `{a.allocate(n), n}`. The block is
later passed to `deallocate` with any count between the requested and the returned one.

Feature-test macro `__cpp_lib_allocate_at_least` (202302L). Present in libstdc++ 16, libc++ 23 and MSVC
19.51; absent in libstdc++ 15 (all four confirmed by compiling; cppreference lists libc++ 15 and MSVC
19.30 as the first versions). Whether a library's own containers call it is a quality-of-implementation
matter that was not checked here.

```cpp
// C++23
// allocate_at_least: the allocator reports how many elements the block it returns can hold,
// so a growing buffer can use the slack that a size-class allocator would otherwise hide.
#include <bit>
#include <cassert>
#include <cstddef>
#include <limits>
#include <memory>
#include <new>
#include <version>

#if defined(__cpp_lib_allocate_at_least)

// Rounds every request up to a power-of-two number of bytes, as a size-class allocator does,
// and says so through allocate_at_least.
template <class T>
class ClassAllocator {
public:
    using value_type = T;

    ClassAllocator() noexcept = default;
    template <class U>
    ClassAllocator(const ClassAllocator<U>&) noexcept {}

    [[nodiscard]] std::allocation_result<T*> allocate_at_least(std::size_t count) {
        if (count > std::numeric_limits<std::size_t>::max() / sizeof(T) / 2) {
            throw std::bad_array_new_length{};
        }
        const std::size_t bytes = std::bit_ceil(count * sizeof(T));
        return {static_cast<T*>(::operator new(bytes)), bytes / sizeof(T)};
    }
    [[nodiscard]] T* allocate(std::size_t count) { return allocate_at_least(count).ptr; }

    // The count passed back may be any value from the one requested to the one returned.
    void deallocate(T* pointer, std::size_t) noexcept { ::operator delete(pointer); }

    template <class U>
    bool operator==(const ClassAllocator<U>&) const noexcept { return true; }
};

int main() {
    ClassAllocator<int> allocator;
    using Traits = std::allocator_traits<ClassAllocator<int>>;

    // 100 ints are 400 bytes; the allocator returns a 512-byte block and reports 128 ints.
    const auto [pointer, count] = Traits::allocate_at_least(allocator, 100);
    assert(count == 128);
    Traits::deallocate(allocator, pointer, count);

    // For an allocator without the member, the traits fall back to allocate(n) and report n.
    std::allocator<double> plain;
    const auto result = std::allocator_traits<std::allocator<double>>::allocate_at_least(plain, 10);
    assert(result.count >= 10);
    plain.deallocate(result.ptr, result.count);
}

#else
int main() {}   // this standard library does not have allocate_at_least
#endif
```

## 4. Library support

| Feature | Standard | libstdc++ | libc++ | MSVC |
|---|---|---|---|---|
| Polymorphic memory resources | C++17 | 9.1 | 16 | 19.13 |
| `polymorphic_allocator<>` members (`new_object` and others) | C++20 | compiled on 15 and 16 | compiled on 23 | compiled on 19.51 |
| `allocate_at_least`, `allocation_result` | C++23 | 16 | 15 | 19.30 |
| `release()` rewinds the initial buffer (LWG 3120) | DR against C++17 | yes (16) | yes (23) | no (19.51) |

## Sources

Retrieved 2026-11-26.

- cppreference, `https://en.cppreference.com/w/cpp/`: `named_req/Allocator`,
  `memory/allocator_traits`, `memory/allocator_traits/allocate_at_least`,
  `memory/allocation_result`, `memory/shared_ptr/allocate_shared`,
  `memory/scoped_allocator_adaptor`, `memory/uses_allocator`, `memory/memory_resource`,
  `memory/memory_resource/allocate`, `memory/memory_resource/is_equal`,
  `memory/polymorphic_allocator`, `memory/polymorphic_allocator/construct`,
  `memory/polymorphic_allocator/new_object`, `memory/polymorphic_allocator/allocate_bytes`,
  `memory/monotonic_buffer_resource` and its `monotonic_buffer_resource`, `do_allocate` and `release`
  pages, `memory/unsynchronized_pool_resource` and its `options` and `release` pages,
  `memory/synchronized_pool_resource`, `memory/pool_options`, `memory/set_default_resource`,
  `compiler_support/17`, `compiler_support/23`.
- Working draft, `https://eel.is/c++draft/`: `allocator.requirements.general`,
  `allocator.traits.members`, `mem.res.private`, `mem.res.pool.options`, `mem.res.pool.overview`,
  `mem.res.monotonic.buffer.general`, `mem.res.global`, `util.smartptr.shared.create`.
- microsoft/STL `stl/inc/memory_resource` (`monotonic_buffer_resource::release`).
