# Asio, coroutines as an I/O abstraction, Seastar, libuv, Folly, and the standard

Checked on 2026-11-26 against the Boost.Asio 1.92 documentation, think-async.com, cppreference, the
Seastar, libuv and Folly repositories and documentation. The two programs were compiled without
warnings and run on GCC 16.2 and Clang 23.1 (Compiler Explorer, Boost 1.92.0), with the one GCC
diagnostic noted in section 1.

## 1. Asio

Asio exists in two forms with the same code: **Boost.Asio** (namespace `boost::asio`, part of Boost)
and **standalone Asio** (namespace `asio`, no Boost dependency). On 2026-11-26 think-async.com lists
Asio 1.38.2 as the latest stable release and 1.39.0 as the development release; Boost 1.92 contains
Asio 1.38. The Networking TS (ISO/IEC TS 19216:2018) was derived from Asio, and Asio still ships
headers with the TS names.

### The model

- **`io_context`** is the event loop. Work happens in the threads that call `run()` (or `poll()`,
  `run_one()`, `poll_one()`). The documentation's guarantee: completion handlers are called only
  from threads that are currently calling `run()`. Asio creates no threads that run user code.
- **An asynchronous operation** (`async_read_some`, `async_accept`, ...) starts the work and takes a
  **completion token** that decides how the result is delivered: a callback, `use_awaitable` for a
  coroutine, `deferred`, `use_future`, `detached`.
- **An executor** says where a handler runs. Every I/O object has one (`socket.get_executor()`), and
  a handler can carry its own (`bind_executor`).
- **A strand** is "a strictly sequential invocation of event handlers". It replaces a mutex around
  per-connection state when several threads run one `io_context`. `asio::make_strand(context)`
  creates one; handlers are bound to it with `bind_executor`, or a coroutine is spawned on it.
  If only one thread calls `run()`, all handlers are already serial (an implicit strand) and an
  explicit strand is pure overhead.
- **On Linux the demultiplexer is epoll.** If `BOOST_ASIO_HAS_IO_URING` is defined, io_uring is used
  for file operations; defining `BOOST_ASIO_DISABLE_EPOLL` as well moves all operations to io_uring
  (documentation, "Platform-Specific Implementation Notes"; standalone Asio spells the macros
  without the `BOOST_` prefix). That is a proactor built on io_uring, without the multishot and
  provided-buffer features of `references/event-loops-epoll-io-uring.md`.
- **Scatter-gather** is limited to `min(64, IOV_MAX)` buffers per operation on Linux.

### Threading layouts

| Layout | How | Use |
|---|---|---|
| one `io_context`, one thread | `io_context context(1); context.run();` | simplest; no locking; one core |
| one `io_context` per core, one thread each | N contexts, connections assigned at accept (or `SO_REUSEPORT` acceptors per context) | thread-per-core: no shared state, no strands. The layout for latency-sensitive servers |
| one `io_context`, a pool of threads | N threads call `run()`; per-connection strands | easy load spreading; handlers migrate between threads, so caches go cold and strands add queueing |

The integer passed to the `io_context` constructor is a concurrency hint: "a suggestion to the
implementation on how many threads it should allow to run simultaneously".

### C++20 coroutines in Asio

`asio::awaitable<T>` is the coroutine return type, `co_spawn(executor, awaitable, token)` starts one,
and `use_awaitable` (or the default `deferred` token) makes an operation awaitable. An operation
that fails throws `system_error` in the coroutine, unless the token is wrapped in `as_tuple`, which
returns the `error_code` as a value. On a hot path prefer `as_tuple`: an orderly close by the peer
is not exceptional, and a throw is slow and may allocate.

```cpp
// C++20
// Boost.Asio echo server and client as C++20 coroutines on one thread. Boost 1.92 (Asio 1.38).
#include <boost/asio.hpp>

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <utility>

namespace {

namespace asio = boost::asio;
using asio::ip::tcp;

// as_tuple turns the error_code into a value: a closed connection is normal, not an exception.
constexpr auto result_token = asio::as_tuple(asio::use_awaitable);

asio::awaitable<void> echo(tcp::socket socket) {
    std::array<char, 1024> data{};
    for (;;) {
        const auto [read_error, length] = co_await socket.async_read_some(asio::buffer(data), result_token);
        if (read_error) co_return;  // end of stream included
        const auto [write_error, written] =
            co_await asio::async_write(socket, asio::buffer(data, length), result_token);
        if (write_error || written != length) co_return;
    }
}

asio::awaitable<void> accept_loop(tcp::acceptor& acceptor) {
    for (;;) {
        auto [error, socket] = co_await acceptor.async_accept(result_token);
        if (error) co_return;  // the acceptor was closed
        socket.set_option(tcp::no_delay(true));
        // Every session runs on the executor it is spawned on. With one thread calling run(),
        // that executor is already serial; with a thread pool, spawn on asio::make_strand(pool).
        asio::co_spawn(acceptor.get_executor(), echo(std::move(socket)), asio::detached);
    }
}

asio::awaitable<int> client(std::uint16_t port, int messages) {
    tcp::socket socket(co_await asio::this_coro::executor);
    co_await socket.async_connect({asio::ip::address_v4::loopback(), port}, asio::use_awaitable);
    socket.set_option(tcp::no_delay(true));
    int echoed = 0;
    std::array<char, 64> out{};
    std::array<char, 64> in{};
    for (int i = 0; i < messages; ++i) {
        out.fill(static_cast<char>('a' + i % 26));
        co_await asio::async_write(socket, asio::buffer(out), asio::use_awaitable);
        co_await asio::async_read(socket, asio::buffer(in), asio::use_awaitable);  // throws system_error on failure
        if (in == out) ++echoed;
    }
    co_return echoed;
}

}  // namespace

int main() {
    asio::io_context context(1);  // concurrency hint 1: a single thread will call run()
    tcp::acceptor acceptor(context, tcp::endpoint(asio::ip::address_v4::loopback(), 0));
    const std::uint16_t port = acceptor.local_endpoint().port();

    int echoed = 0;
    asio::co_spawn(context, accept_loop(acceptor), asio::detached);
    asio::co_spawn(context, client(port, 200), [&](std::exception_ptr failure, int count) {
        if (!failure) echoed = count;
        context.stop();  // run() returns; outstanding coroutines are destroyed with the context
    });
    context.run();

    std::printf("echoed %d of 200 messages\n", echoed);
    return echoed == 200 ? 0 : 1;
}
```

Notes:

- **GCC 16.2 at `-O2` reports `-Wmismatched-new-delete` inside Asio's coroutine frame allocation**
  for this program (the frame is obtained with `std::aligned_alloc` in `detail/memory.hpp` and
  released through the promise's `operator delete`). It compiles cleanly at `-O0` and on Clang 23.1.
  With `-Werror`, add `-Wno-error=mismatched-new-delete` for translation units that use
  `asio::awaitable`; the run above used `-Wno-mismatched-new-delete` on GCC.
- **Lifetime.** A coroutine frame owns its parameters, which is why `echo` takes the socket by
  value. A reference parameter, or a lambda capture used after the first suspension, dangles
  unless the referent outlives the coroutine. `accept_loop` takes the acceptor by reference, and
  `main` keeps it alive until `run()` has returned.
- **Cancellation.** `context.stop()` is a blunt end. Per-operation cancellation uses cancellation
  slots; `asio::experimental::awaitable_operators` gives `||` to race an operation against a timer.
- **`async_read_some` returns what is available; `async_read` loops until the buffer is full.**
  Framing a protocol on top needs the second, or explicit accumulation.

### What allocates in Asio

- Every asynchronous operation needs a block for its state and handler. Asio obtains it through the
  handler's **associated allocator**; the default is the standard allocator. The documentation
  ("Custom Memory Allocation") describes the intended fix: a per-connection allocator that reuses
  one block, since a connection has a known chain of operations. `bind_allocator` attaches one.
- `awaitable` frames are requested through the promise's own `operator new` (in Boost 1.92 it goes
  to Asio's per-thread block cache in `detail/thread_info_base.hpp`, visible in the diagnostic
  above), so a frame is not necessarily a call to the global `operator new`. Count allocations in
  the steady state before relying on either behaviour.
- `any_io_executor` and `std::function`-like erasure in handlers can allocate when the target is
  large. Using a concrete executor type (`io_context::executor_type`) as the I/O object's executor
  removes one level of type erasure.

## 2. C++20 coroutines as an I/O abstraction

A coroutine turns "state machine plus callbacks" into straight-line code. For latency work the
questions are what it allocates and what an await costs.

- **The coroutine state (the frame) is allocated with `operator new`** each time the coroutine is
  called. It holds the promise, the parameters (copied or moved in), and every local and temporary
  that lives across a suspension point.
- **If the promise type declares `operator new`, that one is used**, so a task type can take frames
  from a pool. If the promise also declares an overload taking the coroutine's parameters, the
  arguments are passed to it, which is how an allocator argument reaches the frame.
- **The allocation may be removed (the heap allocation elision optimisation, HALO)** only when the
  frame's lifetime is strictly nested in the caller's and its size is known at the call site
  (cppreference, "Coroutines", "Dynamic allocation"). In practice that needs the coroutine body to
  be visible and inlined, and the returned task not to escape. A coroutine started with `co_spawn`
  or stored in a container outlives its caller, so its frame is never elided. It is an optimisation,
  not a guarantee: no compiler flag turns a missed elision into an error. Treat "one allocation per
  coroutine call" as the rule and prove any exception by counting.
- **The awaiter object lives in the frame**, so per-operation state (an `iovec`, an SQE's data)
  needs no allocation of its own.
- **Resuming is an indirect call** through the frame's resume pointer; suspending stores the
  suspension point. Symmetric transfer (returning a `coroutine_handle` from `await_suspend`) lets
  one coroutine resume another without growing the stack.
- **Exceptions**: `unhandled_exception` is called for anything that escapes the body. For I/O
  results prefer values (`error_code`, `std::expected` in C++23) to exceptions.

The program below counts calls to the global `operator new` for the same coroutine body with two
task types. With the default, eight sessions cost eight allocations. With a promise that takes
frames from a fixed pool, none.

```cpp
// C++20
// What a coroutine allocates: one frame per call, unless the promise supplies the memory.
// Counts calls to the global operator new for the same coroutine body with two task types.
#include <array>
#include <coroutine>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <new>

namespace {
std::size_t heap_allocations = 0;
}

void* operator new(std::size_t size) {
    ++heap_allocations;
    if (void* memory = std::malloc(size)) return memory;
    throw std::bad_alloc();
}
void operator delete(void* memory) noexcept { std::free(memory); }
void operator delete(void* memory, std::size_t) noexcept { std::free(memory); }

namespace {

// Fixed blocks for coroutine frames, handed out from a free list. Single-threaded by design.
class FramePool {
public:
    static constexpr std::size_t block_size = 256;
    static constexpr std::size_t block_count = 64;

    FramePool() {
        for (std::size_t i = 0; i < block_count; ++i) free_[i] = i;
    }

    void* allocate(std::size_t size) {
        if (size > block_size || available_ == 0) std::terminate();  // a sizing error: fail loudly
        return storage_.data() + free_[--available_] * block_size;
    }

    void release(void* memory) {
        const auto offset = static_cast<std::size_t>(static_cast<std::byte*>(memory) - storage_.data());
        free_[available_++] = offset / block_size;
    }

private:
    alignas(std::max_align_t) std::array<std::byte, block_size * block_count> storage_{};
    std::array<std::size_t, block_count> free_{};
    std::size_t available_ = block_count;
};

FramePool frame_pool;

// A stand-in for an event loop: coroutines park here and are resumed when "the socket is readable".
class Reactor {
public:
    struct Readable {
        Reactor& reactor;
        bool await_ready() const noexcept { return false; }
        void await_suspend(std::coroutine_handle<> handle) const { reactor.waiting_[reactor.count_++] = handle; }
        void await_resume() const noexcept {}
    };

    Readable readable() { return Readable{*this}; }  // the awaiter lives in the coroutine frame: no allocation

    void deliver() {
        const std::size_t ready = count_;
        std::array<std::coroutine_handle<>, 64> batch = waiting_;
        count_ = 0;
        for (std::size_t i = 0; i < ready; ++i) batch[i].resume();
    }

private:
    std::array<std::coroutine_handle<>, 64> waiting_{};
    std::size_t count_ = 0;
};

// A detached task: starts at once and frees its frame when the body ends.
struct HeapTask {
    struct promise_type {
        HeapTask get_return_object() const noexcept { return {}; }
        std::suspend_never initial_suspend() const noexcept { return {}; }
        std::suspend_never final_suspend() const noexcept { return {}; }
        void return_void() const noexcept {}
        void unhandled_exception() const noexcept { std::terminate(); }
    };
};

// The same, with the frame taken from the pool: the promise's operator new is used for the frame.
struct PoolTask {
    struct promise_type {
        static void* operator new(std::size_t size) { return frame_pool.allocate(size); }
        static void operator delete(void* memory) noexcept { frame_pool.release(memory); }

        PoolTask get_return_object() const noexcept { return {}; }
        std::suspend_never initial_suspend() const noexcept { return {}; }
        std::suspend_never final_suspend() const noexcept { return {}; }
        void return_void() const noexcept {}
        void unhandled_exception() const noexcept { std::terminate(); }
    };
};

template <typename Task>
Task session(Reactor& reactor, int& handled) {
    std::array<char, 64> message{};  // locals that live across a suspension are part of the frame
    for (int i = 0; i < 3; ++i) {
        co_await reactor.readable();
        message[0] = static_cast<char>(i);
        handled += 1 + message[0] * 0;
    }
}

template <typename Task>
std::size_t allocations_for_sessions(int sessions, int& handled) {
    Reactor reactor;
    const std::size_t before = heap_allocations;
    for (int i = 0; i < sessions; ++i) session<Task>(reactor, handled);
    for (int round = 0; round < 3; ++round) reactor.deliver();
    return heap_allocations - before;
}

}  // namespace

int main() {
    int handled = 0;
    const std::size_t with_heap = allocations_for_sessions<HeapTask>(8, handled);
    const std::size_t with_pool = allocations_for_sessions<PoolTask>(8, handled);
    std::printf("heap frames: %zu allocations for 8 sessions\n", with_heap);
    std::printf("pool frames: %zu allocations for 8 sessions\n", with_pool);
    std::printf("messages handled: %d\n", handled);
    return (with_pool == 0 && handled == 48) ? 0 : 1;
}
```

Rules that follow:

- **Long-lived coroutines, not one per message.** A session coroutine that loops over messages
  allocates once at connection time. A coroutine called per message allocates per message.
- **Keep frames small.** A 64 KiB local array that lives across a `co_await` is 64 KiB per
  connection. Put large buffers in the connection object or a buffer ring.
- **Give the task type a pool if coroutines are created at a high rate**, and decide what happens
  when it is empty (`.claude/skills/cpp-memory-allocators/SKILL.md`).
- **A coroutine parameter passed by reference is a stored reference.** The most common coroutine
  bug is a temporary bound to a `const&` parameter that dies at the first suspension.
- **Check the generated code for the hot loop** when the abstraction is on the critical path: the
  compiler may keep values in the frame (memory) that a hand-written loop would keep in registers.

## 3. Seastar: shared-nothing, thread per core

Seastar (Apache-2.0, developed for ScyllaDB) is a framework, not a library to add to an existing
design. From its documentation:

- **One application thread per core, no shared memory between them.** Requests are sharded onto
  cores; anything that concerns another core is sent to it as a message
  (`smp::submit_to(cpu, lambda)` returns a future for the result). `seastar::sharded<T>` creates
  one instance of a service per core.
- **Futures, promises and continuations**, and C++20 coroutines on top, are the programming model;
  nothing may block the reactor thread.
- **Networking** runs on the POSIX stack, or on Seastar's own user-space TCP/IP stack over DPDK
  (`references/kernel-bypass.md`). Disk I/O uses io_uring or Linux AIO with its own scheduler.
- **Memory** is managed per core by Seastar's allocator, so an object should be freed on the core
  that allocated it.

The gains (no locks, no cache-line transfers, data that stays on one core) are those of any
thread-per-core design; the cost is that the whole program and every library in it must follow the
rules. A blocking call, a mutex or a thread pool written for another model breaks the latency
guarantee. Seastar has no numbered stable releases on GitHub; projects pin a commit.

## 4. libuv and Folly in outline

- **libuv** (MIT, C; 1.53.0 released 2026-09-24) is the event loop of Node.js. Its design document:
  one loop per thread, epoll on Linux, kqueue on macOS and the BSDs, IOCP on Windows; network I/O
  is non-blocking on the loop thread, while file operations, `getaddrinfo` and user work run on a
  global thread pool. Callback-based C API; a reasonable portable base, with no thread-per-core or
  batching facilities of its own.
- **Folly** (Apache-2.0, Meta; released as dated snapshots such as v2026.11.23.00, with no API
  stability promise between them). `folly/io/async` describes itself as an object-oriented wrapper
  around libevent: `EventBase` is the loop (one per thread, with `runInEventBaseThread` for
  cross-thread hand-off), `AsyncSocket` and `AsyncServerSocket` sit on it. Folly also provides
  `folly::coro` coroutines and executors, and lists liburing among its optional dependencies.
  Thrift and Proxygen are built on it; adopting it means adopting its build and its release model.

## 5. The standard: `std::execution` and networking

- **`std::execution` (senders and receivers, P2300) is in the C++26 draft**, in `<execution>`,
  with a coroutine task type (P3552). C++26 is not a published standard on 2026-11-26
  (`.claude/skills/cpp-standards/references/cpp26.md`). Neither libstdc++ 16 nor libc++ 23 defines
  `__cpp_lib_senders` (tested on GCC 16.2 and Clang 23.1 with `-std=c++26`), so it cannot be used
  from a released standard library today. The reference implementation is stdexec
  (github.com/NVIDIA/stdexec, Apache-2.0), a separate library.
- **`std::execution` contains no I/O.** It defines schedulers, senders, receivers and algorithms.
  Sockets, timers and an event loop are not part of it.
- **There is no standard networking library.** The Networking TS was published in 2018 and never
  merged. Proposals exist for a sender-based design (P2762) and for a different direction based on
  IETF TAPS (P3185, P3482); none is in the C++26 draft.

For code written today: Asio (or the platform interface) for I/O, with completion tokens or
coroutines; keep the boundary narrow enough that an executor model can be swapped later.

## 6. Choosing

| Need | Choice |
|---|---|
| portable asynchronous TCP and UDP with a large user base | Asio, one `io_context` per core |
| the lowest latency on a few sockets, Linux | a hand-written loop over non-blocking sockets or io_uring, or a kernel-bypass API; no framework on the hot path |
| a new server designed around shards from the start | Seastar, accepting its rules |
| a C code base, or embedding in a runtime | libuv |
| already inside the Folly ecosystem | Folly `EventBase`, `folly::coro` |

## Sources

- boost.org, Boost.Asio 1.92: "C++20 Coroutines Support", "Strands: Use Threads Without Explicit
  Locking", "Threads and Boost.Asio", "Custom Memory Allocation", "Platform-Specific Implementation
  Notes", "Networking TS compatibility", reference pages `io_context::io_context`, `co_spawn`,
  `make_strand`, `as_tuple`, `strand::dispatch`.
- think-async.com/Asio (release list); github.com/chriskohlhoff/asio (tags).
- cppreference: "Coroutines (C++20)", "Execution control library (since C++26)", "C++26 compiler
  support", "Experimental library features" (Networking TS and later proposals).
- seastar.io ("Shared-nothing Design", "Networking"); github.com/scylladb/seastar `README.md`,
  `doc/tutorial.md`.
- docs.libuv.org, "Design overview"; github.com/libuv/libuv releases.
- github.com/meta/folly (formerly github.com/facebook/folly, which redirects there; checked
  2026-11-30, latest snapshot v2026.11.30.00) `README.md`, `folly/io/async/README.md`, releases.
