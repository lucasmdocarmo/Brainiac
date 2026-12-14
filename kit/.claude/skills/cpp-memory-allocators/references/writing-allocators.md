# Writing allocators correctly

Arena, stack, pool and slab allocators, and the language rules they depend on: alignment, object
lifetime, `std::launder`, pointer arithmetic and comparison, sized deallocation. Each program here is
complete. All six were compiled without warnings and run on GCC 16.2 (libstdc++ 16), Clang 23.1
(libstdc++ 15 and libc++ 23) and MSVC 19.51, and run again on GCC and Clang with
`-fsanitize=address,undefined -fno-sanitize-recover=all`. Checked against cppreference and the working
draft on 2026-11-26.

A custom allocator is undefined behaviour waiting for a reviewer unless each of these has an answer:
where the bytes come from and who returns them; what alignment every block has; when each object's
lifetime starts and ends and who runs the destructor; what happens on exhaustion; which threads may
call it; and how a use after free is detected in tests.

## 1. Choosing the shape

| Allocator | Allocate | Free | Fits | Does not fit |
|---|---|---|---|---|
| Arena (bump, monotonic) | advance a pointer | nothing; everything at once | data with one common lifetime: a request, a frame, a parse | objects freed one by one over a long time |
| Stack (arena with markers) | advance a pointer | rewind to a marker, in reverse order | nested scopes, scratch space inside a function | lifetimes that cross each other |
| Pool (fixed size, free list) | pop a free slot | push the slot | many objects of one type created and destroyed at a high rate | mixed sizes |
| Slab (size classes) | pop from the list of the size class | push to that list | general small objects of several sizes on one thread | large blocks; memory that must return to the system |
| General purpose | see `references/replacement-allocators.md` | | everything else | a path with a latency bound |

Decide the lifetime first. An arena is correct only because nobody needs an individual free; a pool is
bounded only because the capacity was computed from the workload. The allocator does not create these
properties, the design does.

## 2. Arena, with markers for stack use

What to look at in the code:

- **Alignment through `std::align`.** It rounds the cursor up, checks that the object fits and never
  forms a pointer outside the block. A hand-written `(p + a - 1) & ~(a - 1)` on a pointer's integer
  value followed by `if (p + n > end)` can overflow, and forming `p + n` beyond one past the end of
  the block is itself undefined behaviour ([expr.add]), so a compiler may remove the check.
- **Growth.** A full block is not an error: a new block of at least double the size is taken with
  the aligned `operator new`, and the alignment it was allocated with is stored because the matching
  `operator delete` must receive the same value ([new.delete.single]).
- **No destructors.** `make<T>` refuses types that need one. An arena that also runs destructors
  needs a list of (pointer, destroy function) entries; most uses are better served by keeping
  non-trivial objects out of it.
- **Markers.** `mark()` records the position, `rewind()` returns to it, and `ArenaScope` does both
  for a scope, also on an exception. Rewinding must happen in reverse order of marking.
- **Poisoning.** Under AddressSanitizer the arena marks every byte it has not handed out as
  poisoned (`ASAN_POISON_MEMORY_REGION` from `<sanitizer/asan_interface.h>`; the macros expand to
  nothing in a build without ASan). A read through a pointer that survived a `rewind` is then
  reported as "use-after-poison". This was verified with a variant of the program that keeps such a
  pointer: both GCC 16.2 and Clang 23.1 report it.
- **Steady state.** A block released by `rewind` goes back to `operator delete`. Size the first
  block so that the steady state never grows, and assert `block_count() == 1` in the tests.

```cpp
// C++17
// A growing bump arena. allocate() is a pointer bump, there is no per-object free,
// mark() and rewind() give stack (LIFO) use, and under AddressSanitizer every byte that is
// not currently handed out is poisoned, so a use after rewind is reported.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <memory>
#include <new>
#include <type_traits>
#include <utility>

#if defined(__has_include)
#if __has_include(<sanitizer/asan_interface.h>)
#include <sanitizer/asan_interface.h>
#endif
#endif
#if !defined(ASAN_POISON_MEMORY_REGION)
#define ASAN_POISON_MEMORY_REGION(address, size) ((void)(address), (void)(size))
#define ASAN_UNPOISON_MEMORY_REGION(address, size) ((void)(address), (void)(size))
#endif

class Arena {
public:
    struct Marker {
        void* block;
        std::byte* cursor;
    };

    explicit Arena(std::size_t first_block_bytes = 64 * 1024) noexcept : next_block_bytes_(first_block_bytes) {}
    Arena(const Arena&) = delete;
    Arena& operator=(const Arena&) = delete;
    ~Arena() { rewind(Marker{nullptr, nullptr}); }

    // alignment must be a power of two. Throws std::bad_alloc when a new block cannot be obtained.
    [[nodiscard]] void* allocate(std::size_t bytes, std::size_t alignment = alignof(std::max_align_t)) {
        assert(alignment != 0 && (alignment & (alignment - 1)) == 0);
        void* result = bump(bytes, alignment);
        if (result == nullptr) {
            grow(bytes, alignment);
            result = bump(bytes, alignment);
        }
        ASAN_UNPOISON_MEMORY_REGION(result, bytes);
        return result;
    }

    // The arena never runs destructors, so it only creates types that do not need one.
    template <class T, class... Args>
    [[nodiscard]] T* make(Args&&... args) {
        static_assert(std::is_trivially_destructible<T>::value, "the arena does not run destructors");
        return ::new (allocate(sizeof(T), alignof(T))) T(std::forward<Args>(args)...);
    }

    [[nodiscard]] Marker mark() const noexcept { return Marker{head_, cursor_}; }

    // Frees everything allocated after the marker was taken. Markers must be released in
    // reverse order of creation. Every pointer into the released part becomes invalid.
    void rewind(Marker marker) noexcept {
        while (head_ != marker.block) {
            Block* const block = head_;
            head_ = block->previous;
            ASAN_UNPOISON_MEMORY_REGION(block, block->bytes);
            ::operator delete(block, std::align_val_t{block->alignment});
        }
        if (head_ == nullptr) {
            cursor_ = nullptr;
            limit_ = nullptr;
            return;
        }
        cursor_ = marker.cursor;
        limit_ = reinterpret_cast<std::byte*>(head_) + head_->bytes;
        ASAN_POISON_MEMORY_REGION(cursor_, static_cast<std::size_t>(limit_ - cursor_));
    }

    [[nodiscard]] std::size_t block_count() const noexcept {
        std::size_t count = 0;
        for (const Block* block = head_; block != nullptr; block = block->previous) {
            ++count;
        }
        return count;
    }

private:
    struct Block {
        Block* previous;
        std::size_t bytes;       // size of the whole block, header included
        std::size_t alignment;   // what the block was allocated with; operator delete needs it
    };

    // std::align does the rounding without overflow and without leaving the block.
    void* bump(std::size_t bytes, std::size_t alignment) noexcept {
        void* candidate = cursor_;
        std::size_t space = static_cast<std::size_t>(limit_ - cursor_);
        if (cursor_ == nullptr || std::align(alignment, bytes, candidate, space) == nullptr) {
            return nullptr;
        }
        cursor_ = static_cast<std::byte*>(candidate) + bytes;
        return candidate;
    }

    void grow(std::size_t bytes, std::size_t alignment) {
        const std::size_t block_alignment = alignment > alignof(Block) ? alignment : alignof(Block);
        const std::size_t overhead = sizeof(Block) + block_alignment;   // header, then worst-case padding
        if (bytes > std::numeric_limits<std::size_t>::max() - overhead) {
            throw std::bad_alloc{};
        }
        const std::size_t needed = bytes + overhead;
        const std::size_t block_bytes = needed > next_block_bytes_ ? needed : next_block_bytes_;
        void* const raw = ::operator new(block_bytes, std::align_val_t{block_alignment});
        head_ = ::new (raw) Block{head_, block_bytes, block_alignment};
        cursor_ = static_cast<std::byte*>(raw) + sizeof(Block);
        limit_ = static_cast<std::byte*>(raw) + block_bytes;
        ASAN_POISON_MEMORY_REGION(cursor_, static_cast<std::size_t>(limit_ - cursor_));
        if (next_block_bytes_ <= std::numeric_limits<std::size_t>::max() / 2) {
            next_block_bytes_ *= 2;   // geometric growth: a bounded number of blocks for any total
        }
    }

    Block* head_ = nullptr;
    std::byte* cursor_ = nullptr;
    std::byte* limit_ = nullptr;
    std::size_t next_block_bytes_;
};

// Releases everything a scope allocated, also when the scope exits by exception.
class ArenaScope {
public:
    explicit ArenaScope(Arena& arena) noexcept : arena_(arena), marker_(arena.mark()) {}
    ArenaScope(const ArenaScope&) = delete;
    ArenaScope& operator=(const ArenaScope&) = delete;
    ~ArenaScope() { arena_.rewind(marker_); }

private:
    Arena& arena_;
    Arena::Marker marker_;
};

struct Quote {
    double price;
    std::uint32_t size;
};

struct alignas(64) Padded {
    std::uint64_t value = 0;
    std::byte unused[56] = {};   // explicit, so MSVC /W4 does not warn about alignment padding (C4324)
};

int main() {
    Arena arena(1024);

    Quote* const quote = arena.make<Quote>(Quote{101.5, 300});
    assert(quote->size == 300);

    Padded* const padded = arena.make<Padded>(Padded{7, {}});
    assert(reinterpret_cast<std::uintptr_t>(padded) % alignof(Padded) == 0 && padded->value == 7);
    assert(arena.block_count() == 1);

    {
        const ArenaScope scope(arena);
        // More than the first block holds: the arena adds blocks.
        for (int i = 0; i < 1000; ++i) {
            int* const number = arena.make<int>(i);
            assert(*number == i);
        }
        void* const large = arena.allocate(100000, 4096);
        assert(reinterpret_cast<std::uintptr_t>(large) % 4096 == 0);
        assert(arena.block_count() > 1);
    }
    // The scope ended: its blocks are gone, the objects made before it are intact.
    assert(arena.block_count() == 1 && quote->price == 101.5 && padded->value == 7);
}
```

The standard library's version of this is `std::pmr::monotonic_buffer_resource`
(`references/pmr-and-allocator-model.md`). Write your own when you need markers, poisoning, statistics
or a non-virtual call; otherwise use the standard one.

## 3. Fixed-size pool with an intrusive free list

A free slot holds nothing, so it can hold the link to the next free slot. The points that are often
wrong:

- **Slot size and alignment** are the larger of `T`'s and the link's, and the size is rounded up to
  the alignment. A pool of `char` still needs room and alignment for a pointer.
- **Lifetime.** The link is a real object created with placement new in the free slot. `create`
  reads it, then constructs a `T` in the same storage, which ends the link's lifetime. `destroy`
  runs `~T()` and creates a link there again. Nothing is read through a pointer of the wrong type.
  Casting the slot to `FreeSlot*` and writing `next` without creating the object is the common
  shortcut. It is defined only in storage fresh from an allocation function, where an
  implicit-lifetime object such as the link can come into existence implicitly (section 6). Once a
  `T` has lived in the slot, destroying it creates nothing, and the shortcut writes through a
  pointer to an object that does not exist. Create the object and the question does not arise.
- **Exhaustion** returns `nullptr`. Falling back to `new` silently hides a sizing error and puts the
  global allocator back on the hot path; throwing puts an exception there. The caller decides.
- **LIFO reuse.** The slot freed last is handed out first: it is the one most likely to be in cache.
  The cost is that a use after free reads a live object of the same type, which no tool notices.
  In debug builds, poison the slot beyond the link in `destroy` and unpoison it in `create`.
- **Ownership check.** `owns` compares addresses as integers. The built-in `<` on two pointers that
  do not point into the same array has an unspecified result ([expr.rel]), and subtracting them is
  undefined. `std::less<T*>` is the other defined way to order them.
- **Destruction.** The pool does not know which slots are live. Destroying it with live objects
  skips their destructors; the assertion makes that a test failure.
- **Threads.** This pool is for one thread. A thread-local pool per thread is the usual next step,
  and its trap is an object created on one thread and destroyed on another: it would be pushed on
  the wrong thread's list. Either forbid it (assert the owning thread in `destroy`), or return the
  slot to its owner through a queue.

```cpp
// C++20
// A fixed-capacity pool of T. create() and destroy() are a few instructions each and never
// call the system allocator. Free slots are linked through the slots themselves.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <memory>
#include <new>
#include <string>
#include <utility>

template <class T>
class Pool {
public:
    explicit Pool(std::size_t capacity) : capacity_(capacity), memory_(allocate_slots(capacity)) {
        // Link the slots from the last to the first, so the first create() returns the lowest
        // address and consecutive creations are adjacent in memory.
        for (std::size_t i = capacity; i > 0; --i) {
            free_ = ::new (static_cast<void*>(memory_ + (i - 1) * slot_bytes)) FreeSlot{free_};
        }
    }
    Pool(const Pool&) = delete;
    Pool& operator=(const Pool&) = delete;
    ~Pool() {
        assert(live_ == 0);   // objects still alive would never have their destructors run
        ::operator delete(memory_, slot_bytes * capacity_, std::align_val_t{slot_alignment});
    }

    // Returns nullptr when the pool is exhausted; the caller decides what that means.
    template <class... Args>
    [[nodiscard]] T* create(Args&&... args) {
        if (free_ == nullptr) {
            return nullptr;
        }
        FreeSlot* const slot = free_;
        FreeSlot* const next = slot->next;
        T* object = nullptr;
        try {
            object = std::construct_at(static_cast<T*>(static_cast<void*>(slot)), std::forward<Args>(args)...);
        } catch (...) {
            ::new (static_cast<void*>(slot)) FreeSlot{next};   // the constructor threw: the slot stays free
            throw;
        }
        free_ = next;
        ++live_;
        return object;
    }

    // object must have come from create() on this pool and must not have been destroyed yet.
    void destroy(T* object) noexcept {
        assert(owns(object));
        std::destroy_at(object);
        free_ = ::new (static_cast<void*>(object)) FreeSlot{free_};   // last freed is reused first
        --live_;
    }

    // Compared as integers: the built-in < on pointers into different allocations has an
    // unspecified result, and pointer subtraction across allocations is undefined.
    [[nodiscard]] bool owns(const T* object) const noexcept {
        const auto address = reinterpret_cast<std::uintptr_t>(object);
        const auto first = reinterpret_cast<std::uintptr_t>(memory_);
        return address >= first && address - first < capacity_ * slot_bytes && (address - first) % slot_bytes == 0;
    }

    [[nodiscard]] std::size_t capacity() const noexcept { return capacity_; }
    [[nodiscard]] std::size_t live() const noexcept { return live_; }

private:
    struct FreeSlot {
        FreeSlot* next;
    };

    static constexpr std::size_t slot_alignment = alignof(T) > alignof(FreeSlot) ? alignof(T) : alignof(FreeSlot);
    static constexpr std::size_t largest = sizeof(T) > sizeof(FreeSlot) ? sizeof(T) : sizeof(FreeSlot);
    static constexpr std::size_t slot_bytes = (largest + slot_alignment - 1) / slot_alignment * slot_alignment;

    // The byte count is checked before it is computed: slot_bytes * capacity must not wrap.
    static std::byte* allocate_slots(std::size_t capacity) {
        if (capacity > std::numeric_limits<std::size_t>::max() / slot_bytes) {
            throw std::bad_array_new_length{};
        }
        return static_cast<std::byte*>(::operator new(slot_bytes * capacity, std::align_val_t{slot_alignment}));
    }

    std::size_t capacity_;
    std::size_t live_ = 0;
    std::byte* memory_;
    FreeSlot* free_ = nullptr;
};

struct Order {
    std::uint64_t id;
    double price;
    std::string symbol;   // a non-trivial member: destroy() must run the destructor
};

int main() {
    Pool<Order> pool(3);

    Order* const a = pool.create(Order{1, 10.0, "a symbol long enough to allocate on its own"});
    Order* const b = pool.create(Order{2, 20.0, "B"});
    Order* const c = pool.create(Order{3, 30.0, "C"});
    assert(a != nullptr && b != nullptr && c != nullptr && pool.live() == 3);
    [[maybe_unused]] Order* const refused = pool.create(Order{4, 40.0, "D"});   // outside assert: NDEBUG keeps it
    assert(refused == nullptr);                           // exhausted: reported, not hidden

    pool.destroy(b);
    Order* const d = pool.create(Order{5, 50.0, "E"});
    assert(d == b && d->id == 5);                         // the slot freed last is handed out first

    const Order outside{6, 60.0, "F"};
    assert(pool.owns(a) && !pool.owns(&outside));

    pool.destroy(a);
    pool.destroy(c);
    pool.destroy(d);
    assert(pool.live() == 0);
}
```

Handing out indices in place of pointers (a `std::uint32_t` into the slot array) halves the size of
links stored in other objects and survives moving the whole pool; the pool then needs a way to tell a
stale index from a live one, usually a generation counter per slot.

## 4. Slab allocator as a `memory_resource`

Several pools, one per size class, fed by slabs taken from an upstream resource. Written as a
`std::pmr::memory_resource`, it plugs into every `pmr` container.

- **Size classes** are powers of two from 16 to 512 bytes. The rounding wastes up to half of a block
  (internal fragmentation); real allocators use more classes for that reason. Measure the sizes your
  workload requests before choosing classes.
- **Alignment for free.** A block of size S at an offset that is a multiple of S, in a slab aligned
  to 4096, is aligned to S. Rounding the larger of the size and the alignment up to a power of two
  satisfies both.
- **No block header.** `do_deallocate` receives the size and alignment of the original request and
  recomputes the class. This is the same idea as sized deallocation (section 7) and it is why
  passing the wrong size to `deallocate` is undefined behaviour.
- **Slabs are never returned** before the resource is destroyed, and a slab cut for one class is
  never used for another. Memory use follows the peak of each class separately.
- **`do_is_equal`** returns true only for the same object: memory from one slab resource cannot be
  freed through another.

```cpp
// C++20
// A size-class (slab) allocator written as a std::pmr::memory_resource, so every pmr
// container can use it. Requests of up to 512 bytes come from 64 KiB slabs cut into equal
// blocks; larger requests go to the upstream resource. Not thread-safe: one per thread.
#include <array>
#include <bit>
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <list>
#include <map>
#include <memory_resource>
#include <new>
#include <string>
#include <vector>

class SlabResource final : public std::pmr::memory_resource {
public:
    explicit SlabResource(std::pmr::memory_resource* upstream = std::pmr::get_default_resource()) noexcept
        : upstream_(upstream) {}
    SlabResource(const SlabResource&) = delete;
    SlabResource& operator=(const SlabResource&) = delete;
    ~SlabResource() override {
        while (slabs_ != nullptr) {
            Slab* const slab = slabs_;
            slabs_ = slab->next;
            upstream_->deallocate(slab, slab_bytes, slab_alignment);
        }
    }

    [[nodiscard]] std::size_t slab_count() const noexcept { return slab_count_; }

private:
    static constexpr std::size_t smallest_block = 16;
    static constexpr std::size_t largest_block = 512;
    static constexpr std::size_t class_count = 6;            // 16, 32, 64, 128, 256, 512
    static constexpr std::size_t slab_bytes = 64 * 1024;
    static constexpr std::size_t slab_alignment = 4096;      // at least largest_block

    struct FreeBlock {
        FreeBlock* next;
    };
    struct Slab {
        Slab* next;
    };

    // A block of size S sits at a multiple of S inside a slab aligned to 4096, so it is
    // aligned to S. Rounding max(bytes, alignment) up to a power of two therefore satisfies
    // both the size and the alignment of the request.
    static std::size_t block_bytes(std::size_t bytes, std::size_t alignment) noexcept {
        const std::size_t wanted = bytes > alignment ? bytes : alignment;
        return std::bit_ceil(wanted > smallest_block ? wanted : smallest_block);
    }
    static std::size_t class_of(std::size_t block) noexcept {
        return static_cast<std::size_t>(std::countr_zero(block) - std::countr_zero(smallest_block));
    }

    void* do_allocate(std::size_t bytes, std::size_t alignment) override {
        if (bytes > largest_block || alignment > largest_block) {
            return upstream_->allocate(bytes, alignment);
        }
        const std::size_t block = block_bytes(bytes, alignment);
        FreeBlock*& head = free_[class_of(block)];
        if (head == nullptr) {
            refill(head, block);
        }
        FreeBlock* const taken = head;
        head = taken->next;
        return taken;
    }

    // The caller passes back the size and alignment it asked for, so no per-block header is
    // needed to find the size class.
    void do_deallocate(void* pointer, std::size_t bytes, std::size_t alignment) override {
        if (bytes > largest_block || alignment > largest_block) {
            upstream_->deallocate(pointer, bytes, alignment);
            return;
        }
        FreeBlock*& head = free_[class_of(block_bytes(bytes, alignment))];
        head = ::new (pointer) FreeBlock{head};
    }

    bool do_is_equal(const std::pmr::memory_resource& other) const noexcept override { return this == &other; }

    void refill(FreeBlock*& head, std::size_t block) {
        auto* const memory = static_cast<std::byte*>(upstream_->allocate(slab_bytes, slab_alignment));
        slabs_ = ::new (static_cast<void*>(memory)) Slab{slabs_};   // the first block holds the slab link
        ++slab_count_;
        for (std::size_t offset = slab_bytes - block; offset >= block; offset -= block) {
            head = ::new (static_cast<void*>(memory + offset)) FreeBlock{head};
        }
    }

    std::pmr::memory_resource* upstream_;
    std::array<FreeBlock*, class_count> free_{};
    Slab* slabs_ = nullptr;
    std::size_t slab_count_ = 0;
};

// Counts what reaches the upstream resource.
class CountingResource final : public std::pmr::memory_resource {
public:
    [[nodiscard]] std::size_t allocations() const noexcept { return allocations_; }
    [[nodiscard]] std::size_t live() const noexcept { return live_; }

private:
    void* do_allocate(std::size_t bytes, std::size_t alignment) override {
        void* const pointer = std::pmr::new_delete_resource()->allocate(bytes, alignment);
        ++allocations_;
        ++live_;
        return pointer;
    }
    void do_deallocate(void* pointer, std::size_t bytes, std::size_t alignment) override {
        std::pmr::new_delete_resource()->deallocate(pointer, bytes, alignment);
        --live_;
    }
    bool do_is_equal(const std::pmr::memory_resource& other) const noexcept override { return this == &other; }

    std::size_t allocations_ = 0;
    std::size_t live_ = 0;
};

struct alignas(64) CacheLine {
    std::uint64_t value = 0;
    std::byte unused[56] = {};
};

int main() {
    CountingResource upstream;
    {
        SlabResource slabs(&upstream);

        // 10000 list nodes and 10000 map nodes: a handful of slabs, not 20000 upstream calls.
        std::pmr::list<int> numbers(&slabs);
        std::pmr::map<int, std::pmr::string> names(&slabs);
        for (int i = 0; i < 10000; ++i) {
            numbers.push_back(i);
            names.emplace(i, "a value long enough to leave the small-string buffer");
        }
        assert(upstream.allocations() == slabs.slab_count() && slabs.slab_count() < 64);

        // Churn reuses freed blocks: no new slab.
        const std::size_t before = slabs.slab_count();
        for (int round = 0; round < 100; ++round) {
            for (int i = 0; i < 1000; ++i) { numbers.pop_front(); }
            for (int i = 0; i < 1000; ++i) { numbers.push_back(i); }
        }
        assert(slabs.slab_count() == before);

        // Alignment is honoured for over-aligned types.
        std::pmr::vector<CacheLine> lines(4, &slabs);
        assert(reinterpret_cast<std::uintptr_t>(lines.data()) % alignof(CacheLine) == 0);

        // A request above the largest class passes through to the upstream resource.
        const std::size_t upstream_before = upstream.allocations();
        std::pmr::vector<std::byte> big(100000, &slabs);
        assert(upstream.allocations() == upstream_before + 1 && big.size() == 100000);
    }
    // Containers first, then the slab resource: everything went back upstream.
    assert(upstream.live() == 0);
}
```

## 5. Alignment

- An alignment is a power of two. `alignof(std::max_align_t)` is the strictest fundamental
  alignment: 16 on x86-64 Linux, 8 with MSVC on x64 (measured). `__STDCPP_DEFAULT_NEW_ALIGNMENT__`,
  the alignment `operator new(std::size_t)` guarantees, is 16 on all three compilers.
- **`alignas(N)`** on a type or variable requests a stricter alignment. `sizeof` is rounded up to a
  multiple of it. MSVC warns (C4324, level 4) when that adds padding; the examples write the padding
  out.
- **Over-aligned types and `new`** (C++17, P0035R4: GCC 7, Clang 4, MSVC 19.12). A new-expression,
  `std::allocator` and the containers call `operator new(std::size_t, std::align_val_t)` when
  `alignof(T)` exceeds the default new alignment. Before C++17 the new-expression did not pass the
  alignment (GCC 16.2 warns about it in C++14 mode with `-Waligned-new`, enabled by `-Wall`).
  The matching `operator delete` must be given the same alignment.
- **`std::aligned_alloc(alignment, size)`** (C++17, from C11): the size must be a multiple of the
  alignment. C11 as corrected by DR 460 makes the call fail with a null pointer otherwise
  (cppreference), but glibc 2.39 returned a block for `std::aligned_alloc(64, 100)` (run on
  Compiler Explorer at `-O0 -fno-builtin`, 2026-11-30): round the size up and rely on neither
  behaviour. The Microsoft C runtime does not have it, because its
  `free` cannot release aligned blocks; use `_aligned_malloc` and `_aligned_free` there, and never
  mix the pairs. `posix_memalign` is the POSIX alternative (alignment a power of two and a multiple
  of `sizeof(void*)`).
- **`std::align(alignment, size, ptr, space)`** (C++11) works inside storage you own: it advances
  `ptr` to the next aligned address and reduces `space` by the padding, or returns `nullptr` and
  changes nothing if `size` bytes do not fit. It does not step over the object: the caller adds
  `size` afterwards. A non-power-of-two alignment is undefined behaviour.
- **UBSan** (`-fsanitize=alignment`, part of `-fsanitize=undefined`) reports an access through a
  misaligned pointer. Run allocator tests with it.

```cpp
// C++17
// The four ways to get aligned storage, and the deallocation function each one needs.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <memory>
#include <new>
#include <vector>
#if defined(_WIN32)
#include <malloc.h>   // _aligned_malloc, _aligned_free
#endif

struct alignas(64) Counter {
    std::uint64_t value = 0;
    std::byte unused[56] = {};
};
static_assert(alignof(Counter) == 64 && sizeof(Counter) == 64);

bool is_aligned(const void* pointer, std::size_t alignment) noexcept {
    return reinterpret_cast<std::uintptr_t>(pointer) % alignment == 0;
}

// The C library route. std::aligned_alloc needs a size that is a multiple of the alignment
// and does not exist in the Microsoft C runtime, which has its own pair of functions.
void* aligned_bytes(std::size_t bytes, std::size_t alignment) noexcept {
    const std::size_t rounded = (bytes + alignment - 1) / alignment * alignment;
#if defined(_WIN32)
    return _aligned_malloc(rounded, alignment);
#else
    return std::aligned_alloc(alignment, rounded);
#endif
}
void free_aligned_bytes(void* pointer) noexcept {
#if defined(_WIN32)
    _aligned_free(pointer);
#else
    std::free(pointer);
#endif
}

int main() {
    // 1. alignas on the type. Automatic and static objects are aligned by the compiler, and
    //    since C++17 new-expressions and std::allocator call the aligned operator new for a
    //    type whose alignment exceeds __STDCPP_DEFAULT_NEW_ALIGNMENT__.
    Counter on_stack;
    const auto on_heap = std::make_unique<Counter>();
    const std::vector<Counter> in_vector(8);
    assert(is_aligned(&on_stack, 64) && is_aligned(on_heap.get(), 64) && is_aligned(in_vector.data(), 64));
    static_assert(alignof(Counter) > __STDCPP_DEFAULT_NEW_ALIGNMENT__);

    // 2. The aligned allocation function for raw storage. The same alignment goes to the
    //    deallocation function.
    void* const page = ::operator new(4096, std::align_val_t{4096});
    assert(is_aligned(page, 4096));
    ::operator delete(page, std::align_val_t{4096});

    // 3. The C library.
    void* const block = aligned_bytes(100, 64);
    assert(block != nullptr && is_aligned(block, 64));
    free_aligned_bytes(block);

    // 4. std::align inside storage you already own: it moves the pointer forward to the next
    //    aligned address and shrinks the remaining space, or returns nullptr if the object
    //    would not fit.
    alignas(std::max_align_t) std::byte buffer[256];
    void* cursor = buffer + 1;                 // deliberately misaligned
    std::size_t space = sizeof(buffer) - 1;
    void* const slot = std::align(alignof(Counter), sizeof(Counter), cursor, space);
    assert(slot != nullptr && is_aligned(slot, 64) && space >= sizeof(Counter));
    Counter* const counter = ::new (slot) Counter{};
    assert(counter->value == 0);

    cursor = static_cast<std::byte*>(cursor) + sizeof(Counter);   // the caller advances past the object
    space -= sizeof(Counter);
    assert(std::align(alignof(Counter), 4096, cursor, space) == nullptr);   // does not fit: nothing changes
}
```

## 6. Object lifetime in raw storage

Storage and objects are different things. An allocator hands out storage; an object exists in it only
after something creates it.

- **Create explicitly**: placement new, or `std::construct_at(p, args...)` (C++20), which is the
  same thing and usable in constant expressions. **Destroy explicitly**: `std::destroy_at(p)`
  (C++17) or `p->~T()`. Storage with a destroyed object in it can be reused or released.
- **Use the pointer that creation returned.** A pointer to the storage (`std::byte*`, or the result
  of casting it) does not point to the object. To get from the storage back to the object, use
  `std::launder(reinterpret_cast<T*>(storage))` (C++17).
- **Reusing storage for a new object of the same type.** Since C++20 the old pointer, reference and
  name refer to the new object when the new object exactly overlays the old one, has the same type
  and the old one was not a `const` complete object ([basic.life]; "transparently replaceable").
  Before C++20 a type with a `const` or reference member was excluded. When in doubt, keep the
  pointer returned by the new placement new.
- **Implicit-lifetime types** are scalars, arrays, and classes that are aggregates without a
  user-provided destructor or that have a trivial constructor and a trivial destructor
  ([basic.types.general], [class.prop]). For these, some operations create the objects that make the
  program defined: `malloc`, `calloc`, `realloc`, `aligned_alloc`, `operator new`,
  `std::allocator<T>::allocate`, `memcpy` and `memmove`, and starting the lifetime of an array of
  `unsigned char` or `std::byte` (not of `char`). This is P0593R6, C++20, applied to earlier
  standards as a defect report. It is why `static_cast<Header*>(std::malloc(n))` followed by a write
  is defined. It does not make a `std::string` appear in `malloc`ed memory.
- **Bytes that came from outside** (a socket buffer, a mapped file, shared memory written by another
  process) contain no object of your type. Reading them through `reinterpret_cast<Header*>` is
  undefined behaviour and can also fault on a misaligned address. The defined ways:
  `std::memcpy` into an object (every standard; compilers emit a plain load), `std::bit_cast` from
  an array of bytes (C++20), or `std::start_lifetime_as<T>(p)` (C++23), which starts the lifetime of
  a `T` in place and keeps the bytes. `T` must be an implicit-lifetime type and the storage must be
  aligned for it.
- **Support for `std::start_lifetime_as`** (P2590R2, `__cpp_lib_start_lifetime_as`): libstdc++ 16
  and MSVC 19.51 have it; libstdc++ 15 and libc++ 23 do not (cppreference support table, and
  confirmed by compiling). `std::is_implicit_lifetime` (C++23, P2674R1): libstdc++ 16, libc++ 20,
  MSVC 19.51. Guard both with the feature-test macro and keep the `memcpy` path.

```cpp
// C++23
// Object lifetime in storage you manage yourself.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>
#include <string>
#include <type_traits>
#include <version>

struct Header {            // an implicit-lifetime type: an aggregate with a trivial destructor
    std::uint32_t length;
    std::uint16_t type;
    std::uint16_t flags;
};
static_assert(std::is_trivially_copyable_v<Header> && sizeof(Header) == 8);
#if defined(__cpp_lib_is_implicit_lifetime)
static_assert(std::is_implicit_lifetime_v<Header> && !std::is_implicit_lifetime_v<std::string>);
#endif

int main() {
    // 1. A non-trivial type in raw storage: construct, use, destroy. Nothing is implicit here.
    alignas(std::string) std::byte storage[sizeof(std::string)];
    std::string* const text = std::construct_at(reinterpret_cast<std::string*>(storage), "created in place");
    assert(text->size() == 16);

    //    Reaching the object from the storage, and not from the pointer construct_at returned,
    //    needs std::launder: `storage` points to a byte, not to the string that lives there.
    std::string* const again = std::launder(reinterpret_cast<std::string*>(storage));
    assert(again == text && *again == "created in place");

    std::destroy_at(text);   // the storage is now free for another object

    // 2. Implicit-lifetime types: malloc, operator new, memcpy and a few other operations
    //    create the objects that make the program defined. No constructor call is needed
    //    before the first write. (C++20, and applied to earlier standards as a defect report.)
    void* const raw = std::malloc(4 * sizeof(Header));
    if (raw == nullptr) {   // allocation failure is a run-time condition: checked, not asserted
        return 1;
    }
    Header* const headers = static_cast<Header*>(raw);   // an array of 4 Header exists here
    headers[3] = Header{64, 2, 0};
    assert(headers[3].length == 64);
    std::free(raw);

    // 3. Bytes that arrived from outside (a socket, a file, shared memory). Reading them as a
    //    Header through a cast pointer is undefined: no Header object was ever created there.
    alignas(Header) unsigned char wire[sizeof(Header)] = {};
    const Header sent{128, 7, 1};
    std::memcpy(wire, &sent, sizeof(sent));              // stands in for recv()

    //    Portable in every standard: copy the bytes into an object. Compilers turn this into
    //    a plain load, and it has no alignment requirement on the source.
    Header copied;
    std::memcpy(&copied, wire, sizeof(copied));
    assert(copied.length == 128 && copied.type == 7);

#if defined(__cpp_lib_start_lifetime_as)
    //    C++23: start the lifetime of a Header in place, keeping the bytes. No copy. The
    //    storage must be suitably aligned and large enough.
    const Header* const in_place = std::start_lifetime_as<Header>(wire);
    assert(in_place->length == 128 && in_place->flags == 1);
#endif
}
```

### Pointer rules that allocator code runs into

| Operation | Rule |
|---|---|
| `p + n` outside the array `p` points into (beyond one past its end) | undefined behaviour, even if never dereferenced ([expr.add]) |
| `p < q` for pointers into different allocations | unspecified result ([expr.rel]); use `std::less` or compare `std::uintptr_t` values |
| `p - q` for pointers into different arrays | undefined behaviour |
| a pointer one past the end of object A that equals the address of object B | does not point to B; accessing B through it is undefined |
| `reinterpret_cast<std::uintptr_t>(p)` and back | implementation-defined mapping; the round trip of an unchanged value gives the original pointer |
| building a pointer from an integer computed from another object's address | the standard gives no guarantee that the result can be used to reach that object; derive every pointer from the block's own base pointer |
| reading an object through a pointer to an unrelated type | undefined behaviour, except through `char`, `unsigned char` and `std::byte` |
| using a pointer after its storage was released | the pointer value is invalid; even comparing it is implementation-defined |

The examples follow one discipline: every pointer handed out is derived by pointer arithmetic from the
block's base pointer, integers are used only to test alignment and ownership, and typed access happens
only through a pointer returned by a placement new.

## 7. Sized deallocation and class-specific allocation functions

- **Sized deallocation (C++14).** `operator delete(void*, std::size_t)` receives the size of the
  object being deleted, so a size-class allocator can find the class without a lookup or a header.
  GCC enables it by default for C++14 and later (`-fsized-deallocation`); Clang does so since
  Clang 19; `__cpp_sized_deallocation` is defined as 201309 on GCC 16.2, Clang 23.1 and MSVC 19.51.
  The size passed must equal the size passed to the allocation ([new.delete.single]). A program
  that replaces the sized global `operator delete` shall also replace the unsized one; one that
  replaces the unsized form should also replace the sized one, whose default forwards to the unsized
  form today and, the draft warns, might not in the future.
- **A size that is wrong is undefined behaviour.** The classic source is deleting a derived object
  through a base pointer whose destructor is not virtual. With a virtual destructor the size of the
  dynamic type is passed.
- **Class-specific `operator new` and `operator delete`** route one type to its own storage without
  touching the call sites. `operator delete(void*, std::size_t)` as a member receives the size. A
  derived class inherits the functions, so the size test in the example is required.
- **What this does not cover:** `std::make_shared<T>` and containers do not use a class-specific
  `operator new`; they allocate through their allocator.

```cpp
// C++17
// Class-specific allocation functions with sized deallocation: every Message comes from a
// fixed block of slots, and operator delete is told the size, so it needs no header.
#include <cassert>
#include <cstddef>
#include <cstdint>
#include <new>

class Message {
public:
    explicit Message(std::uint64_t sequence) noexcept : sequence_(sequence) {}
    [[nodiscard]] std::uint64_t sequence() const noexcept { return sequence_; }

    static void* operator new(std::size_t size) {
        if (size != sizeof(Message) || free_ == nullptr) {   // a derived class, or no slot left
            return ::operator new(size);
        }
        Slot* const slot = free_;
        free_ = slot->next;
        return slot;
    }

    // The compiler passes the size of the object being deleted. For a class with a virtual
    // destructor that is the size of the dynamic type.
    static void operator delete(void* pointer, std::size_t size) noexcept {
        if (pointer == nullptr) {
            return;
        }
        if (!from_slots(pointer)) {
            ::operator delete(pointer, size);
            return;
        }
        assert(size == sizeof(Message));
        free_ = ::new (pointer) Slot{free_};
    }

    [[nodiscard]] static bool from_slots(const void* pointer) noexcept {
        const auto address = reinterpret_cast<std::uintptr_t>(pointer);
        const auto first = reinterpret_cast<std::uintptr_t>(&storage_[0]);
        return address >= first && address - first < sizeof(storage_);
    }

private:
    struct Slot {
        Slot* next;
    };
    static constexpr std::size_t slot_count = 4;
    static Slot* link_slots() noexcept;

    alignas(std::max_align_t) static inline std::byte storage_[slot_count * 16] = {};
    static inline Slot* free_ = link_slots();

    std::uint64_t sequence_;
};
static_assert(sizeof(Message) <= 16 && alignof(Message) <= alignof(std::max_align_t));

Message::Slot* Message::link_slots() noexcept {
    Slot* head = nullptr;
    for (std::size_t i = slot_count; i > 0; --i) {
        head = ::new (static_cast<void*>(&storage_[(i - 1) * 16])) Slot{head};
    }
    return head;
}

int main() {
    Message* const first = new Message(1);
    Message* const second = new Message(2);
    assert(Message::from_slots(first) && Message::from_slots(second) && second->sequence() == 2);

    delete first;                                  // calls Message::operator delete(first, sizeof(Message))
    Message* const third = new Message(3);
    assert(third == first);                        // the slot was reused

    Message* extra[3] = {new Message(4), new Message(5), new Message(6)};
    assert(Message::from_slots(extra[0]) && Message::from_slots(extra[1]));
    assert(!Message::from_slots(extra[2]));        // the fifth live message came from the global heap

    for (Message* const message : extra) {
        delete message;
    }
    delete second;
    delete third;
}
```

## 8. Testing an allocator

| Check | How |
|---|---|
| No access outside a block or after release | ASan build; poison what is not handed out (section 2) |
| Alignment of every returned block | assert `address % alignment == 0` in the tests for each alignment you support; UBSan |
| Nothing reaches the system allocator in steady state | a counting upstream resource (section 4) or a counting `operator new` (`references/allocation-cost-and-detection.md`) and an assertion on the count |
| Behaviour at exhaustion | a test that fills the allocator and checks the documented result (`nullptr`, exception, growth) |
| No overlap, nothing lost | a randomised test: allocate and free in random order with a seed, fill each block with a pattern derived from its address, verify the pattern before each free, and compare the allocator's counters with a `std::set` of live blocks |
| Thread contract | TSan build (`-fsanitize=thread`) of a test that uses the allocator the way the design allows, and an assertion on the owning thread where it is single-threaded |
| Latency | a benchmark that records the distribution up to p99.99 and the maximum, not the mean, with the allocator in its steady state and at the moment it grows |

ASan and a custom allocator hide each other's information: ASan cannot see a use after free inside a
block the allocator still owns. Two remedies: poisoning, as above; or a build option that makes the
allocator forward every request to `operator new`, so the sanitizer sees individual blocks.

## Sources

Retrieved 2026-11-26.

- cppreference, `https://en.cppreference.com/w/cpp/`: `memory/align`, `memory/c/aligned_alloc`,
  `memory/new/operator_new`, `memory/new/operator_delete`, `memory/new/align_val_t`,
  `language/alignas`, `utility/launder`, `memory/construct_at`, `memory/destroy_at`,
  `memory/start_lifetime_as`, `named_req/ImplicitLifetimeType`, `types/is_implicit_lifetime`,
  `language/lifetime`, `language/object`, `numeric/bit_cast`, `compiler_support/17`,
  `compiler_support/20`, `compiler_support/23`.
- Working draft, `https://eel.is/c++draft/`: `intro.object`, `basic.life`, `basic.types.general`,
  `basic.align`, `basic.compound`, `basic.stc.dynamic.deallocation`, `expr.add`, `expr.delete`,
  `expr.new`, `new.delete.single`, `new.delete.placement`, `ptr.launder`, `obj.lifetime`,
  `c.malloc`, `mem.res.private`.
- GCC manual: `https://gcc.gnu.org/onlinedocs/gcc/C_002b_002b-Dialect-Options.html`
  (`-fsized-deallocation`), `Instrumentation-Options.html`.
- Clang 19 release notes: `https://releases.llvm.org/19.1.0/tools/clang/docs/ReleaseNotes.html`.
- AddressSanitizer: `https://clang.llvm.org/docs/AddressSanitizer.html`; the poisoning macros are
  declared in `sanitizer/asan_interface.h`, shipped with GCC and Clang (used and run here under ASan).
- Microsoft: `https://learn.microsoft.com/en-us/cpp/c-runtime-library/reference/aligned-malloc`,
  `https://learn.microsoft.com/en-us/cpp/overview/visual-cpp-language-conformance`.
- Linux man-pages: `https://man7.org/linux/man-pages/man3/posix_memalign.3.html`.
