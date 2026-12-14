# Event loops on Linux: epoll, kqueue in outline, io_uring in depth

Checked on 2026-11-26 against the Linux man pages (man-pages project, man7.org), the liburing 2.15
man pages and headers (released 2026-06-29), and the kernel documentation. The three programs were
compiled without warnings on GCC 16.2 and Clang 23.1 with `-Wall -Wextra -Wpedantic -Werror -O2` and
run on Compiler Explorer (Linux 7.0 kernel, 6.8 user-space headers). The liburing program was built
there together with the liburing 2.15 sources, because Compiler Explorer does not offer liburing as a
library; the review log describes how.

## 1. What an event loop costs

A network thread spends its time in three places: waiting for readiness or completion, moving bytes
between the socket and user memory, and running the handler. The first two are system calls on the
classic path. Each one is a mode switch into the kernel and back, and a blocking one can also be a
context switch if the thread sleeps. The design questions are therefore:

- how many system calls per message (one `epoll_wait` plus one `recv` plus one `send` is three);
- whether the thread sleeps when idle (a wake-up after an interrupt costs a scheduler pass and cold
  caches) or spins (a full core, see `references/socket-tuning.md`);
- whether the loop ever allocates, locks or changes the interest set per message.

Count them, do not estimate: `strace -c -f -p <pid>` for a few seconds gives calls per kind, and
`perf trace -s -p <pid>` gives the same with minimum, average and maximum time per call
(`references/measuring-and-review.md`).

## 2. epoll

`epoll(7)` keeps an interest list in the kernel and returns the ready subset. Three calls:
`epoll_create1`, `epoll_ctl` (add, modify, delete), `epoll_wait` (also `epoll_pwait`, and
`epoll_pwait2` since Linux 5.11, which takes a `timespec` for timeouts below one millisecond).

### Level-triggered and edge-triggered

- **Level-triggered (the default).** `epoll_wait` reports a descriptor for as long as the condition
  holds. In the words of `epoll(7)`, it is then "simply a faster poll(2)". A handler that reads only
  part of the data is called again on the next wait. This is the forgiving mode.
- **Edge-triggered (`EPOLLET`).** An event is delivered when the state changes, that is when new data
  arrives or buffer space becomes free. Data that was already there produces no further event. The
  man page gives the two rules: use non-blocking descriptors, and go back to waiting only after
  `read` or `write` has returned `EAGAIN`.

  For a stream socket the man page allows one shortcut: a `read` that returns fewer bytes than asked
  for has emptied the socket. For datagram sockets the only test is `EAGAIN`.

Edge-triggered mode saves work in two cases: a descriptor registered once for `EPOLLIN | EPOLLOUT`
(level-triggered `EPOLLOUT` would report a writable socket on every wait, forcing an `epoll_ctl` to
switch it on and off), and several threads waiting on one epoll instance (only one of them is woken
per edge, per `epoll(7)`).

Its cost is starvation: a busy connection that never returns `EAGAIN` keeps the loop in one handler.
The man page's remedy is a ready list: mark the connection ready, serve a bounded amount, and go
round the ready connections before waiting again.

### Flags that matter

| Flag | Since | Meaning (from `epoll_ctl(2)`) |
|---|---|---|
| `EPOLLET` | 2.6 | edge-triggered delivery for this descriptor |
| `EPOLLONESHOT` | 2.6.2 | after one event the descriptor is disabled until re-armed with `EPOLL_CTL_MOD`; the tool for handing a connection to one worker of a pool, at the price of one `epoll_ctl` per event |
| `EPOLLRDHUP` | 2.6.17 | the peer closed its writing half; lets a handler see the half-close without a `read` returning 0 |
| `EPOLLEXCLUSIVE` | 4.5 | when one descriptor (a listener) is in several epoll instances, wake one or more of them instead of all. Only with `EPOLL_CTL_ADD`; a later `EPOLL_CTL_MOD` on that pair fails; it combines only with `EPOLLIN`, `EPOLLOUT`, `EPOLLWAKEUP`, `EPOLLET` |
| `EPOLLHUP`, `EPOLLERR` | 2.6 | always reported, whether asked for or not |

`EPOLLEXCLUSIVE` reduces the thundering herd for the layout "one listener, one epoll instance per
thread". The other layout is `SO_REUSEPORT`: one listening socket per thread, and the kernel spreads
connections between them (`references/socket-tuning.md`). With a single epoll instance shared by
several threads, edge-triggered delivery already wakes one thread only.

### The accept loop and the read loop

Mistakes here are the usual source of stalls:

- **Accept until `EAGAIN`.** One readiness report can cover many queued connections. With an
  edge-triggered listener, accepting only one leaves the rest waiting for a connection that may
  never come.
- **`ECONNABORTED` and `EINTR` are not failures of the listener.** Continue with the next one.
- **`EMFILE`, `ENFILE`, `ENOBUFS`, `ENOMEM` leave the connection in the queue.** A level-triggered
  listener then reports readiness on every wait and the loop spins. Keep the listener
  level-triggered so that nothing is lost, and handle the condition: stop accepting until a
  descriptor is freed, or keep one spare descriptor to accept and close with.
- **Use `accept4` with `SOCK_NONBLOCK | SOCK_CLOEXEC`.** It saves two `fcntl` calls and closes the
  window in which a forked child inherits the socket.
- **Read and write until `EAGAIN`, handle `EINTR`, treat 0 from `recv` as end of stream.**
- **Pass `MSG_NOSIGNAL` to `send`**, or a peer that has gone away kills the process with `SIGPIPE`.
- **After closing a descriptor, later events of the same batch may still name it.** Closing the
  last descriptor of an open file description removes it from the epoll set, but events already
  copied out are not recalled. Mark the slot closed and check, as the example does. If the
  descriptor was duplicated (`dup`, `fork`), it stays in the set until every duplicate is closed:
  use `EPOLL_CTL_DEL` first.
- **Carry an index or a pointer in `epoll_event.data`, not only the descriptor number.** Descriptor
  numbers are reused as soon as they are closed.

The program below is a complete edge-triggered echo server. It keeps all connection state in a fixed
array, registers each connection once, and performs no allocation and no `epoll_ctl` per message.
A client thread sends 200 messages through it and checks every echo.

```cpp
// C++20
// Edge-triggered epoll echo server with a loopback self-test. Linux only.
#include <arpa/inet.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/socket.h>
#include <unistd.h>

#include <array>
#include <cerrno>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <thread>

namespace {

void require(bool ok, const char* what) {
    if (!ok) {
        std::perror(what);
        std::abort();
    }
}

// close(2) releases the descriptor even when it reports an error, and must not be retried; the
// failure is reported rather than dropped.
void close_fd(int fd) {
    if (::close(fd) != 0) std::perror("close");
}

// The sockets API takes every address family through sockaddr*. The kernel copies the bytes;
// no C++ code reads the object through the other type, so this cast is the accepted idiom.
sockaddr* as_sockaddr(sockaddr_in& address) { return reinterpret_cast<sockaddr*>(&address); }

constexpr std::size_t max_connections = 64;
constexpr std::uint64_t listener_tag = max_connections;  // values of epoll_event.data.u64
constexpr std::uint64_t stop_tag = max_connections + 1;

struct Connection {
    int fd = -1;
    std::size_t length = 0;  // bytes read into buffer
    std::size_t sent = 0;    // bytes of them already written back
    std::array<char, 4096> buffer{};
};

class EchoServer {
public:
    EchoServer() {
        epoll_fd_ = ::epoll_create1(EPOLL_CLOEXEC);
        require(epoll_fd_ >= 0, "epoll_create1");
        stop_fd_ = ::eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
        require(stop_fd_ >= 0, "eventfd");
        listen_fd_ = ::socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
        require(listen_fd_ >= 0, "socket");

        sockaddr_in address{};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        address.sin_port = 0;  // the kernel picks a free port
        require(::bind(listen_fd_, as_sockaddr(address), sizeof address) == 0, "bind");
        require(::listen(listen_fd_, SOMAXCONN) == 0, "listen");
        socklen_t size = sizeof address;
        require(::getsockname(listen_fd_, as_sockaddr(address), &size) == 0, "getsockname");
        port_ = ntohs(address.sin_port);

        // Level-triggered listener: if accepting stops early (EMFILE), the next wait reports it again.
        // EPOLLEXCLUSIVE (Linux 4.5) matters when several epoll instances watch one listener.
        add(listen_fd_, EPOLLIN | EPOLLEXCLUSIVE, listener_tag);
        add(stop_fd_, EPOLLIN, stop_tag);
    }

    ~EchoServer() {
        for (Connection& connection : connections_) {
            if (connection.fd >= 0) close_fd(connection.fd);
        }
        close_fd(listen_fd_);
        close_fd(stop_fd_);
        close_fd(epoll_fd_);
    }

    EchoServer(const EchoServer&) = delete;
    EchoServer& operator=(const EchoServer&) = delete;

    [[nodiscard]] std::uint16_t port() const { return port_; }

    void stop() const {
        const std::uint64_t one = 1;
        require(::write(stop_fd_, &one, sizeof one) == sizeof one, "write eventfd");
    }

    void run() {
        std::array<epoll_event, 32> events{};
        for (;;) {
            const int count = ::epoll_wait(epoll_fd_, events.data(), static_cast<int>(events.size()), -1);
            if (count < 0) {
                require(errno == EINTR, "epoll_wait");
                continue;
            }
            for (int i = 0; i < count; ++i) {
                const std::uint64_t tag = events[static_cast<std::size_t>(i)].data.u64;
                if (tag == stop_tag) return;
                if (tag == listener_tag) {
                    accept_all();
                } else {
                    drive(connections_[tag]);  // readable, writable, hang-up and error all end up here
                }
            }
        }
    }

private:
    void add(int fd, std::uint32_t interest, std::uint64_t tag) const {
        epoll_event event{};
        event.events = interest;
        event.data.u64 = tag;
        require(::epoll_ctl(epoll_fd_, EPOLL_CTL_ADD, fd, &event) == 0, "epoll_ctl");
    }

    // Accept until the queue is empty: one readiness report can stand for many connections.
    void accept_all() {
        for (;;) {
            const int fd = ::accept4(listen_fd_, nullptr, nullptr, SOCK_NONBLOCK | SOCK_CLOEXEC);
            if (fd < 0) {
                if (errno == EINTR || errno == ECONNABORTED) continue;  // that connection is gone, try the next
                if (errno == EAGAIN) return;                            // queue drained
                std::perror("accept4");  // EMFILE, ENFILE, ENOBUFS, ENOMEM: leave the rest queued
                return;
            }
            std::size_t slot = 0;
            while (slot < max_connections && connections_[slot].fd >= 0) ++slot;
            if (slot == max_connections) {
                close_fd(fd);  // full: refuse, never grow on the event thread
                continue;
            }
            const int on = 1;
            require(::setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on) == 0, "TCP_NODELAY");
            connections_[slot].fd = fd;
            connections_[slot].length = 0;
            connections_[slot].sent = 0;
            // Registered once, for both directions, edge-triggered: no epoll_ctl on the data path.
            add(fd, EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET, slot);
            drive(connections_[slot]);  // data may have arrived before the registration
        }
    }

    // Edge-triggered rule: keep going until recv or send reports EAGAIN, because no new event
    // arrives for data or buffer space that was already there.
    void drive(Connection& connection) {
        if (connection.fd < 0) return;  // closed earlier in this batch of events
        for (;;) {
            while (connection.sent < connection.length) {
                const ssize_t written = ::send(connection.fd, connection.buffer.data() + connection.sent,
                                               connection.length - connection.sent, MSG_NOSIGNAL);
                if (written > 0) {
                    connection.sent += static_cast<std::size_t>(written);
                } else if (errno == EINTR) {
                    continue;
                } else if (errno == EAGAIN) {
                    return;  // send buffer full: EPOLLOUT fires when there is room again
                } else {
                    return close_connection(connection);
                }
            }
            connection.length = 0;
            connection.sent = 0;
            const ssize_t received = ::recv(connection.fd, connection.buffer.data(), connection.buffer.size(), 0);
            if (received > 0) {
                connection.length = static_cast<std::size_t>(received);
            } else if (received == 0) {
                return close_connection(connection);  // orderly shutdown by the peer
            } else if (errno == EINTR) {
                continue;
            } else if (errno == EAGAIN) {
                return;  // drained: wait for the next edge
            } else {
                return close_connection(connection);
            }
        }
    }

    static void close_connection(Connection& connection) {
        close_fd(connection.fd);  // closing the last descriptor also removes it from the epoll set
        connection.fd = -1;
    }

    int epoll_fd_ = -1;
    int stop_fd_ = -1;
    int listen_fd_ = -1;
    std::uint16_t port_ = 0;
    std::array<Connection, max_connections> connections_{};
};

// A blocking client: sends fixed-size messages and checks each echo.
int run_client(std::uint16_t port, int messages) {
    const int fd = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    require(fd >= 0, "client socket");
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = htons(port);
    require(::connect(fd, as_sockaddr(address), sizeof address) == 0, "connect");
    const int on = 1;
    require(::setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on) == 0, "TCP_NODELAY");

    int echoed = 0;
    std::array<char, 64> out{};
    std::array<char, 64> in{};
    for (int i = 0; i < messages; ++i) {
        out.fill(static_cast<char>('a' + i % 26));
        require(::send(fd, out.data(), out.size(), MSG_NOSIGNAL) == static_cast<ssize_t>(out.size()), "send");
        std::size_t got = 0;
        while (got < in.size()) {
            const ssize_t n = ::recv(fd, in.data() + got, in.size() - got, 0);
            require(n > 0, "recv");
            got += static_cast<std::size_t>(n);
        }
        if (std::memcmp(out.data(), in.data(), out.size()) == 0) ++echoed;
    }
    close_fd(fd);
    return echoed;
}

}  // namespace

int main() {
    EchoServer server;
    std::thread loop([&server] { server.run(); });
    const int echoed = run_client(server.port(), 200);
    server.stop();
    loop.join();
    std::printf("echoed %d of 200 messages\n", echoed);
    return echoed == 200 ? 0 : 1;
}
```

What the example leaves out on purpose: a bound on the work done for one connection per turn (the
ready list above), time-outs, and back-pressure when a peer does not read. A production loop needs
all three.

### Busy polling with epoll

`epoll_wait` with a time-out of 0 never sleeps, so a loop around it removes the wake-up latency and
costs a core. The kernel can also poll the NIC queue from inside `epoll_wait` instead of waiting for
the interrupt (NAPI busy polling): `references/socket-tuning.md` gives the sysctls, the per-epoll
`EPIOCSPARAMS` ioctl (Linux 6.9) and the condition that every socket in the epoll instance comes from
the same receive queue.

## 3. kqueue in outline

kqueue is the FreeBSD, macOS and other BSD equivalent. Not compiled here: the examples in this skill
are Linux programs. From the FreeBSD `kqueue(2)` manual page:

- `kqueue()` creates the queue; one call, `kevent()`, both submits a list of changes and returns a
  list of events, so registering interest and waiting can share one system call.
- Interest is expressed as filters: `EVFILT_READ` and `EVFILT_WRITE` for descriptors, and also
  timers, signals, process and file-system events, which on Linux need `timerfd`, `signalfd` and
  other descriptors.
- `EV_CLEAR` resets the state after the event is retrieved, which gives edge-triggered behaviour;
  `EV_ONESHOT` delivers once and removes the filter; `EV_DISPATCH` disables the source after
  delivery until it is re-enabled.
- The event carries the amount of data available (`data`) and a user pointer (`udata`).

Code that must run on both systems normally sits on a library that hides the difference: Asio and
libuv use epoll on Linux and kqueue on macOS and the BSDs (`references/asio-coroutines-frameworks.md`).

## 4. io_uring

io_uring (Linux 5.1) replaces "ask for readiness, then make the call" with "describe the operation,
get its result later". Two rings shared between the kernel and the process carry the traffic:

- the **submission queue (SQ)**: the application writes submission queue entries (SQEs, 64 bytes,
  one per operation) and advances the tail;
- the **completion queue (CQ)**: the kernel writes completion queue entries (CQEs, 16 bytes:
  `user_data`, `res`, `flags`) and advances its tail; the application advances the head.

`res` is the return value of the operation, or a negated `errno` value. `errno` itself is not used.
`user_data` is copied from the SQE and is the only link between a completion and its request.

Three system calls exist: `io_uring_setup`, `io_uring_enter` (submit, wait, or both) and
`io_uring_register`. liburing wraps them and the ring arithmetic; use it rather than the raw
interface, which the next program shows only to make the mechanism visible.

### The mechanism, without the library

```cpp
// C++20
// io_uring without liburing: set up the rings, queue two requests, submit both with one system
// call, read the completions from shared memory. Linux 5.6 or later (IORING_OP_SEND and RECV).
#include <linux/io_uring.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <cerrno>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string_view>

namespace {

void require(bool ok, const char* what) {
    if (!ok) {
        std::perror(what);
        std::abort();
    }
}

// close(2) releases the descriptor even when it reports an error, and must not be retried; the
// failure is reported rather than dropped.
void close_fd(int fd) {
    if (::close(fd) != 0) std::perror("close");
}

template <typename T>
T* at(void* base, unsigned offset) {
    return static_cast<T*>(static_cast<void*>(static_cast<char*>(base) + offset));
}

struct Ring {
    int fd = -1;
    unsigned* sq_head = nullptr;  // written by the kernel
    unsigned* sq_tail = nullptr;  // written by the application
    unsigned* sq_mask = nullptr;
    unsigned* sq_array = nullptr;
    io_uring_sqe* sqes = nullptr;
    unsigned* cq_head = nullptr;  // written by the application
    unsigned* cq_tail = nullptr;  // written by the kernel
    unsigned* cq_mask = nullptr;
    io_uring_cqe* cqes = nullptr;
    unsigned local_tail = 0;      // entries filled but not yet published
};

Ring make_ring(unsigned entries) {
    io_uring_params params{};
    // One thread submits and reaps, and completion work runs when that thread asks for events.
    params.flags = IORING_SETUP_SINGLE_ISSUER | IORING_SETUP_DEFER_TASKRUN;  // Linux 6.0 and 6.1
    long fd = ::syscall(SYS_io_uring_setup, entries, &params);
    if (fd < 0 && errno == EINVAL) {  // older kernel: plain ring
        params = io_uring_params{};
        fd = ::syscall(SYS_io_uring_setup, entries, &params);
    }
    require(fd >= 0, "io_uring_setup (blocked by seccomp or kernel.io_uring_disabled?)");
    require((params.features & IORING_FEAT_SINGLE_MMAP) != 0, "kernel older than 5.4");

    Ring ring;
    ring.fd = static_cast<int>(fd);
    const std::size_t sq_bytes = params.sq_off.array + params.sq_entries * sizeof(unsigned);
    const std::size_t cq_bytes = params.cq_off.cqes + params.cq_entries * sizeof(io_uring_cqe);
    void* rings = ::mmap(nullptr, std::max(sq_bytes, cq_bytes), PROT_READ | PROT_WRITE,
                         MAP_SHARED | MAP_POPULATE, ring.fd, IORING_OFF_SQ_RING);
    require(rings != MAP_FAILED, "mmap rings");
    void* entries_area = ::mmap(nullptr, params.sq_entries * sizeof(io_uring_sqe), PROT_READ | PROT_WRITE,
                                MAP_SHARED | MAP_POPULATE, ring.fd, IORING_OFF_SQES);
    require(entries_area != MAP_FAILED, "mmap sqes");

    ring.sq_head = at<unsigned>(rings, params.sq_off.head);
    ring.sq_tail = at<unsigned>(rings, params.sq_off.tail);
    ring.sq_mask = at<unsigned>(rings, params.sq_off.ring_mask);
    ring.sq_array = at<unsigned>(rings, params.sq_off.array);
    ring.sqes = static_cast<io_uring_sqe*>(entries_area);
    ring.cq_head = at<unsigned>(rings, params.cq_off.head);
    ring.cq_tail = at<unsigned>(rings, params.cq_off.tail);
    ring.cq_mask = at<unsigned>(rings, params.cq_off.ring_mask);
    ring.cqes = at<io_uring_cqe>(rings, params.cq_off.cqes);
    ring.local_tail = *ring.sq_tail;
    return ring;
}

// Claim the next submission entry. Nothing is visible to the kernel until publish().
io_uring_sqe& next_sqe(Ring& ring) {
    const unsigned index = ring.local_tail & *ring.sq_mask;
    ++ring.local_tail;
    ring.sq_array[index] = index;
    io_uring_sqe& sqe = ring.sqes[index];
    sqe = io_uring_sqe{};
    return sqe;
}

// Publish the filled entries: a release store, so the kernel sees complete entries.
void publish(Ring& ring) {
    std::atomic_ref<unsigned>(*ring.sq_tail).store(ring.local_tail, std::memory_order_release);
}

}  // namespace

int main() {
    Ring ring = make_ring(8);

    std::array<int, 2> pair{};
    require(::socketpair(AF_UNIX, SOCK_STREAM, 0, pair.data()) == 0, "socketpair");

    constexpr std::string_view message = "one system call for two operations";
    std::array<char, 64> received{};

    io_uring_sqe& receive = next_sqe(ring);
    receive.opcode = IORING_OP_RECV;
    receive.fd = pair[0];
    receive.addr = reinterpret_cast<std::uintptr_t>(received.data());  // the ABI carries addresses as integers
    receive.len = static_cast<unsigned>(received.size());
    receive.user_data = 1;

    io_uring_sqe& send = next_sqe(ring);
    send.opcode = IORING_OP_SEND;
    send.fd = pair[1];
    send.addr = reinterpret_cast<std::uintptr_t>(message.data());
    send.len = static_cast<unsigned>(message.size());
    send.user_data = 2;

    publish(ring);
    // Submit two entries and wait for two completions: one transition into the kernel.
    const long submitted = ::syscall(SYS_io_uring_enter, ring.fd, 2U, 2U, IORING_ENTER_GETEVENTS, nullptr, 0);
    require(submitted == 2, "io_uring_enter");

    unsigned head = *ring.cq_head;
    const unsigned tail = std::atomic_ref<unsigned>(*ring.cq_tail).load(std::memory_order_acquire);
    int completions = 0;
    for (; head != tail; ++head) {
        const io_uring_cqe& cqe = ring.cqes[head & *ring.cq_mask];
        // res is the result of the operation, or a negated errno value; errno itself is not used.
        std::printf("user_data %llu res %d\n", static_cast<unsigned long long>(cqe.user_data), cqe.res);
        require(cqe.res == static_cast<int>(message.size()), "operation failed");
        ++completions;
    }
    std::atomic_ref<unsigned>(*ring.cq_head).store(head, std::memory_order_release);  // hand the slots back

    const bool same = std::memcmp(received.data(), message.data(), message.size()) == 0;
    close_fd(pair[0]);
    close_fd(pair[1]);
    close_fd(ring.fd);
    return completions == 2 && same ? 0 : 1;
}
```

Things to notice: both operations entered the kernel with one `io_uring_enter`; the receive was
queued first and completed second, because completions arrive in the order operations finish; the
tail and head updates are the whole synchronisation with the kernel.

### Why it can beat a readiness loop, and when it does not

- **Batching.** Many SQEs go in with one system call, and the same call can wait for completions
  (`io_uring_submit_and_wait`). A readiness loop pays one call per `recv` and per `send`.
- **No readiness round trip.** With `IORING_FEAT_FAST_POLL` (Linux 5.7) a receive on an empty socket
  is parked on an internal poll and runs when data arrives; no worker thread is used for it.
- **Multishot requests** keep producing completions from one SQE.
- **Kernel-selected buffers** let the application keep fewer buffers than connections.

None of this is free. A request and its completion cost kernel work that a direct `recv` on a ready
socket does not; a ring used with one SQE per `io_uring_enter` makes as many system calls as epoll
does. Whether a workload gains depends on batch size and on the features used, so compare both
loops on the real traffic, with latency percentiles and system-call counts.

### Features, with the kernel version each needs

Versions are from the liburing 2.15 man pages (`io_uring_setup(2)`, `io_uring_enter(2)`,
`io_uring_register(2)` and the `io_uring_prep_*(3)` pages).

| Feature | Since | What it does and what it costs |
|---|---|---|
| `IORING_OP_ACCEPT`, `IORING_OP_CONNECT` | 5.5 | accept and connect as ring operations |
| `IORING_OP_SEND`, `IORING_OP_RECV` | 5.6 | send and receive (`SENDMSG` and `RECVMSG` since 5.3) |
| `IORING_FEAT_FAST_POLL` | 5.7 | operations that would block wait on internal poll instead of a worker thread |
| `IORING_SETUP_SQPOLL` | 5.1; without registered files 5.11; unprivileged 5.13 | a kernel thread polls the SQ, so submission needs no system call while it is awake. After `sq_thread_idle` milliseconds idle it sets `IORING_SQ_NEED_WAKEUP` and the application must call `io_uring_enter` with `IORING_ENTER_SQ_WAKEUP` (`io_uring_submit` does this). It burns a second core; `IORING_SETUP_SQ_AFF` pins it to `sq_thread_cpu`. The man page's own caution: evaluate case by case, it is not an automatic gain |
| Registered buffers (`io_uring_register_buffers`) | 5.1 | pages are pinned and mapped once instead of per operation; used by the `_fixed` operations and by `io_uring_prep_send_zc_fixed`. Pinned memory counts against `RLIMIT_MEMLOCK` |
| Registered files (`io_uring_register_files`), direct descriptors | 5.1; sparse tables 5.19 | the kernel keeps a reference instead of taking and dropping one per operation. Set `IOSQE_FIXED_FILE` and pass the table index |
| Registered ring descriptor (`io_uring_register_ring_fd`) | 5.18 | removes the reference count on the ring's own descriptor in `io_uring_enter`; matters in threaded programs, where the file table is shared |
| `IORING_SETUP_SUBMIT_ALL` | 5.18 | keep submitting a batch after one entry fails |
| `IORING_SETUP_COOP_TASKRUN` | 5.19 | completions no longer interrupt the task with an inter-processor interrupt; they run at the next kernel transition |
| Provided buffer rings (`io_uring_setup_buf_ring`) | 5.19 | a ring of buffers shared with the kernel; a request with `IOSQE_BUFFER_SELECT` takes one when data is ready. The CQE names the buffer in `flags >> IORING_CQE_BUFFER_SHIFT`. Ring size is a power of two, at most 32768 |
| Multishot accept (`io_uring_prep_multishot_accept`) | 5.19 | one SQE, one CQE per connection, while `IORING_CQE_F_MORE` is set |
| `IORING_RECVSEND_POLL_FIRST`, `IORING_CQE_F_SOCK_NONEMPTY` | 5.19 | skip the first receive attempt on a socket expected to be empty; learn from the CQE whether more data is waiting |
| Multishot receive (`io_uring_prep_recv_multishot`) | 6.0 | one SQE, one CQE per chunk of data; requires provided buffers. Ends when a CQE lacks `IORING_CQE_F_MORE` (for example `-ENOBUFS` when the buffer ring is empty): re-arm it |
| `IORING_SETUP_SINGLE_ISSUER` | 6.0 | promise that one task submits; the kernel enforces it (`-EEXIST`) and uses it to optimise |
| Zero-copy send (`io_uring_prep_send_zc`) | 6.0; `sendmsg_zc` 6.1 | see below |
| `IORING_SETUP_DEFER_TASKRUN` | 6.1 | completion work is run only when the application calls `io_uring_enter` with `IORING_ENTER_GETEVENTS` (any of the wait functions). Requires `SINGLE_ISSUER`. The application must wait regularly or completions are not delivered |
| NAPI busy polling (`io_uring_register_napi`) | 6.9 | the ring busy-polls the NIC queues of its sockets while waiting |
| Receive bundles (`IORING_RECVSEND_BUNDLE`) | 6.10 | one completion fills several provided buffers |
| Incremental buffer consumption (`IOU_PBUF_RING_INC`) | 6.12 | a large provided buffer is consumed piece by piece; `IORING_CQE_F_BUF_MORE` says the buffer is not finished |
| Zero-copy receive (`IORING_OP_RECV_ZC`) | 6.15 | payload is received into registered user memory. The kernel document lists the NIC requirements: header/data split, flow steering and RSS configured by the administrator |

For a thread-per-core server the usual combination is `SINGLE_ISSUER | DEFER_TASKRUN`, multishot
accept, multishot receive from a provided buffer ring, and one `io_uring_submit_and_wait` per loop
turn. Check support at start-up, not by kernel version string: `io_uring_queue_init_params` fails
with `-EINVAL` for unknown flags, and `io_uring_get_probe` reports which opcodes exist.

### A server with those features

The program is complete and was run: a client thread sends 200 messages through it. Link with
`-luring`.

```cpp
// C++20
// liburing echo server with a loopback self-test: multishot accept, multishot receive into a
// provided buffer ring, one io_uring_enter per loop turn. Needs Linux 6.1 (DEFER_TASKRUN) and
// liburing 2.4 or later (io_uring_setup_buf_ring); link with -luring.
#include <liburing.h>

#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sys/socket.h>
#include <unistd.h>

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <thread>

namespace {

constexpr unsigned buffer_count = 256;  // a power of two, at most 32768
constexpr unsigned buffer_size = 2048;
constexpr int buffer_group = 0;

enum class Op : std::uint64_t { accept = 1, receive = 2, send = 3 };

// user_data: operation in the top byte, buffer id in the middle, descriptor in the low 32 bits.
constexpr std::uint64_t tag(Op op, int fd, unsigned buffer = 0) {
    return (static_cast<std::uint64_t>(op) << 56) | (static_cast<std::uint64_t>(buffer) << 32) |
           static_cast<std::uint32_t>(fd);
}
constexpr Op op_of(std::uint64_t data) { return static_cast<Op>(data >> 56); }
constexpr int fd_of(std::uint64_t data) { return static_cast<int>(data & 0xffffffffU); }
constexpr unsigned buffer_of(std::uint64_t data) { return static_cast<unsigned>((data >> 32) & 0xffffU); }

void require(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "%s failed\n", what);
        std::abort();
    }
}

// close(2) releases the descriptor even when it reports an error, and must not be retried; the
// failure is reported rather than dropped.
void close_fd(int fd) {
    if (::close(fd) != 0) std::perror("close");
}

class Server {
public:
    explicit Server(std::uint16_t port) : storage_(std::make_unique<char[]>(std::size_t{buffer_count} * buffer_size)) {
        io_uring_params params{};
        params.flags = IORING_SETUP_SINGLE_ISSUER      // only this thread submits (Linux 6.0)
                     | IORING_SETUP_DEFER_TASKRUN      // completion work runs inside our wait (Linux 6.1)
                     | IORING_SETUP_CQSIZE;            // multishot requests post many completions
        params.cq_entries = 4096;
        require(io_uring_queue_init_params(256, &ring_, &params) == 0, "io_uring_queue_init_params");

        int error = 0;
        buffers_ = io_uring_setup_buf_ring(&ring_, buffer_count, buffer_group, 0, &error);  // Linux 5.19
        require(buffers_ != nullptr, "io_uring_setup_buf_ring");
        for (unsigned id = 0; id < buffer_count; ++id) {
            io_uring_buf_ring_add(buffers_, buffer(id), buffer_size, static_cast<unsigned short>(id),
                                  io_uring_buf_ring_mask(buffer_count), static_cast<int>(id));
        }
        io_uring_buf_ring_advance(buffers_, static_cast<int>(buffer_count));

        listen_fd_ = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
        require(listen_fd_ >= 0, "socket");
        const int on = 1;
        require(::setsockopt(listen_fd_, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on) == 0, "SO_REUSEADDR");
        sockaddr_in address{};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        address.sin_port = htons(port);
        require(::bind(listen_fd_, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "bind");
        require(::listen(listen_fd_, SOMAXCONN) == 0, "listen");
        socklen_t size = sizeof address;
        require(::getsockname(listen_fd_, reinterpret_cast<sockaddr*>(&address), &size) == 0, "getsockname");
        port_ = ntohs(address.sin_port);
        arm_accept();
    }

    ~Server() {
        if (io_uring_free_buf_ring(&ring_, buffers_, buffer_count, buffer_group) != 0) {
            std::fputs("io_uring_free_buf_ring failed\n", stderr);  // -errno; nothing else to undo here
        }
        io_uring_queue_exit(&ring_);
        close_fd(listen_fd_);
    }

    Server(const Server&) = delete;
    Server& operator=(const Server&) = delete;

    [[nodiscard]] std::uint16_t port() const { return port_; }

    // Serves until the given number of connections have been closed by their peers.
    void run(unsigned connections) {
        while (closed_ < connections) {
            // Submits everything queued since the last turn and waits for one completion or more.
            require(io_uring_submit_and_wait(&ring_, 1) >= 0, "io_uring_submit_and_wait");
            unsigned head = 0;
            unsigned seen = 0;
            io_uring_cqe* cqe = nullptr;
            io_uring_for_each_cqe(&ring_, head, cqe) {
                handle(*cqe);
                ++seen;
            }
            io_uring_cq_advance(&ring_, seen);  // one store for the whole batch
        }
    }

private:
    char* buffer(unsigned id) { return storage_.get() + std::size_t{id} * buffer_size; }

    io_uring_sqe* sqe() {
        io_uring_sqe* entry = io_uring_get_sqe(&ring_);
        if (entry == nullptr) {  // submission queue full: flush it and take the freed slot
            require(io_uring_submit(&ring_) >= 0, "io_uring_submit");
            entry = io_uring_get_sqe(&ring_);
            require(entry != nullptr, "io_uring_get_sqe");
        }
        return entry;
    }

    void arm_accept() {
        io_uring_sqe* entry = sqe();
        io_uring_prep_multishot_accept(entry, listen_fd_, nullptr, nullptr, SOCK_CLOEXEC);  // Linux 5.19
        io_uring_sqe_set_data64(entry, tag(Op::accept, listen_fd_));
    }

    void arm_receive(int fd) {
        io_uring_sqe* entry = sqe();
        io_uring_prep_recv_multishot(entry, fd, nullptr, 0, 0);  // Linux 6.0; the kernel picks the buffer
        entry->flags |= IOSQE_BUFFER_SELECT;
        entry->buf_group = buffer_group;
        io_uring_sqe_set_data64(entry, tag(Op::receive, fd));
    }

    void queue_send(int fd, unsigned id) {
        io_uring_sqe* entry = sqe();
        io_uring_prep_send(entry, fd, buffer(id) + sent_[id], length_[id] - sent_[id], MSG_NOSIGNAL);
        io_uring_sqe_set_data64(entry, tag(Op::send, fd, id));
    }

    void recycle(unsigned id) {
        io_uring_buf_ring_add(buffers_, buffer(id), buffer_size, static_cast<unsigned short>(id),
                              io_uring_buf_ring_mask(buffer_count), 0);
        io_uring_buf_ring_advance(buffers_, 1);
    }

    void handle(const io_uring_cqe& cqe) {
        const std::uint64_t data = io_uring_cqe_get_data64(&cqe);
        const int fd = fd_of(data);
        const bool more = (cqe.flags & IORING_CQE_F_MORE) != 0;  // the multishot request is still armed
        switch (op_of(data)) {
        case Op::accept:
            if (cqe.res >= 0) arm_receive(cqe.res);  // res is the new descriptor
            if (!more) arm_accept();
            break;
        case Op::receive:
            if ((cqe.flags & IORING_CQE_F_BUFFER) != 0) {
                const unsigned id = cqe.flags >> IORING_CQE_BUFFER_SHIFT;
                if (cqe.res > 0) {
                    length_[id] = static_cast<unsigned>(cqe.res);
                    sent_[id] = 0;
                    queue_send(fd, id);  // the buffer stays ours until the send completes
                } else {
                    recycle(id);
                }
            }
            if (cqe.res == -ENOBUFS) {
                arm_receive(fd);  // the buffer ring ran dry: sizing problem, count it in real code
            } else if (cqe.res <= 0) {
                close_fd(fd);      // end of stream or error; the request is finished
                ++closed_;
            } else if (!more) {
                arm_receive(fd);
            }
            break;
        case Op::send: {
            const unsigned id = buffer_of(data);
            if (cqe.res > 0 && sent_[id] + static_cast<unsigned>(cqe.res) < length_[id]) {
                sent_[id] += static_cast<unsigned>(cqe.res);  // short send: queue the rest
                queue_send(fd, id);
            } else {
                recycle(id);
            }
            break;
        }
        }
    }

    io_uring ring_{};
    io_uring_buf_ring* buffers_ = nullptr;
    std::unique_ptr<char[]> storage_;
    std::array<unsigned, buffer_count> length_{};
    std::array<unsigned, buffer_count> sent_{};
    int listen_fd_ = -1;
    std::uint16_t port_ = 0;
    unsigned closed_ = 0;
};

// A blocking client: sends fixed-size messages and checks each echo.
int run_client(std::uint16_t port, int messages) {
    const int fd = ::socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    require(fd >= 0, "client socket");
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = htons(port);
    require(::connect(fd, reinterpret_cast<const sockaddr*>(&address), sizeof address) == 0, "connect");
    const int on = 1;
    require(::setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on) == 0, "TCP_NODELAY");

    int echoed = 0;
    std::array<char, 64> out{};
    std::array<char, 64> in{};
    for (int i = 0; i < messages; ++i) {
        out.fill(static_cast<char>('a' + i % 26));
        require(::send(fd, out.data(), out.size(), MSG_NOSIGNAL) == static_cast<ssize_t>(out.size()), "send");
        std::size_t got = 0;
        while (got < in.size()) {
            const ssize_t n = ::recv(fd, in.data() + got, in.size() - got, 0);
            require(n > 0, "recv");
            got += static_cast<std::size_t>(n);
        }
        if (std::memcmp(out.data(), in.data(), out.size()) == 0) ++echoed;
    }
    close_fd(fd);
    return echoed;
}

}  // namespace

int main() {
    Server server(0);  // port 0: the kernel picks one. The ring belongs to this thread.
    int echoed = 0;
    std::thread client([&] { echoed = run_client(server.port(), 200); });
    server.run(1);
    client.join();
    std::printf("echoed %d of 200 messages\n", echoed);
    return echoed == 200 ? 0 : 1;
}
```

Points the code depends on:

- **The ring belongs to the thread that created it.** With `IORING_SETUP_DEFER_TASKRUN` the waits
  must come from the submitting thread. One ring per thread is the design this flag is for.
- **`io_uring_get_sqe` returns null when the SQ is full.** Submit and retry; never dereference
  without the check.
- **A provided buffer is the application's from the CQE until it is put back.** The example sends
  from it and recycles it only when the send has completed. Recycling earlier lets the kernel
  overwrite data that is still being sent.
- **`io_uring_buf_ring_add` takes the offset from the current tail**: 0 when one buffer is added
  and then committed with `io_uring_buf_ring_advance`, increasing by one when several are added
  before a single advance (both forms are in the example).
- **A multishot request that stops must be re-armed.** Test `IORING_CQE_F_MORE` on every CQE,
  whatever `res` is.
- **The CQ must be large enough for bursts.** Multishot requests post completions without new
  submissions. With `IORING_FEAT_NODROP` (Linux 5.5) overflowing completions are kept in a kernel
  list instead of being lost, at a cost; size the CQ with `IORING_SETUP_CQSIZE` so that it does not
  happen in normal operation.
- **Closing while operations are in flight.** The example closes the descriptor when the receive
  ends, although a send for that connection may still be queued. A real server counts operations in
  flight per connection and closes when the count reaches zero, or uses direct descriptors, so that
  a reused descriptor number cannot receive another connection's data.
- **Data passed by pointer must stay valid until the completion**, not only until submission, for
  buffers; structures such as `msghdr` and `sockaddr` must stay valid until the request has been
  submitted (liburing man pages, NOTES sections).

### Zero-copy send

`io_uring_prep_send_zc` asks the kernel to transmit from the user pages without copying them. From
its man page and `io_uring_enter(2)`:

- it usually produces **two CQEs**: the first carries the result of the send and has
  `IORING_CQE_F_MORE`; the second, flagged `IORING_CQE_F_NOTIF`, says the memory may be reused. The
  buffer must not be modified until the notification arrives;
- zero copy "is not guaranteed and may fall back to copying"; with `IORING_SEND_ZC_REPORT_USAGE`
  the notification's `res` contains `IORING_NOTIF_USAGE_ZC_COPIED` when the data was copied;
- a protocol without support fails with `-EOPNOTSUPP`;
- `io_uring_prep_send_zc_fixed` sends from a registered buffer and avoids pinning pages per call.

The economics are those of `MSG_ZEROCOPY` (`references/socket-tuning.md`): page pinning and the
notification cost more than copying a small message. It is a tool for large payloads, not for a
100-byte order.

### Security posture: where io_uring is switched off

io_uring is a large kernel interface and has had many vulnerabilities. Before designing around it,
find out whether the deployment allows it:

- **The sysctl `kernel.io_uring_disabled`** (kernel sysctl documentation): `0`, the default, lets
  every process create rings; `1` restricts creation to processes with `CAP_SYS_ADMIN` or in the
  group named by `kernel.io_uring_group`; `2` disables creation for everyone. `io_uring_setup` then
  fails with `EPERM`. Existing rings keep working.
- **Docker's default seccomp profile blocks `io_uring_setup`, `io_uring_enter` and
  `io_uring_register`** (Docker documentation, "Seccomp security profiles for Docker", which gives
  container escapes as the reason). A containerised service needs a custom profile to use io_uring.
- **Google** reported in June 2023 that 60% of the submissions to its kernel exploit reward
  programme used io_uring, and that it had disabled io_uring in ChromeOS, made it unreachable for
  apps on Android through seccomp, and disabled it on its production servers (Google Security Blog,
  "Learnings from kCTF VRP's 42 Linux kernel exploits submissions").

So: probe at start-up, keep an epoll path (or a library that has one) if the program must run where
io_uring is forbidden, and treat the choice as an operations decision as much as a performance one.
Changing the sysctl or the seccomp profile is the administrator's action.

## 5. Choosing

| Situation | Choice | Reason |
|---|---|---|
| Portable code, moderate connection counts | Asio or libuv over epoll and kqueue | maintained, portable, good enough until a measurement says otherwise |
| Linux only, few sockets, latency-critical, dedicated core | non-blocking sockets in a busy loop, or kernel bypass | no wait call at all; `references/socket-tuning.md`, `references/kernel-bypass.md` |
| Linux only, many connections, system calls dominate the profile | io_uring with batching and multishot, one ring per core | fewer transitions per message |
| Containers or hardened hosts | epoll, with io_uring as an option probed at start-up | io_uring may be blocked |
| Storage and network in one loop | io_uring | files have no useful readiness model under epoll |

## 6. Mistakes

| Mistake | What goes wrong | Correct form |
|---|---|---|
| `EPOLLET` with one `read` per event | data left in the socket produces no new event: the connection stalls | read until `EAGAIN` |
| `EPOLLET` on a blocking descriptor | the draining loop blocks the whole event thread on the last read | `SOCK_NONBLOCK` |
| level-triggered `EPOLLOUT` always registered | `epoll_wait` returns immediately for every writable socket: a busy loop by accident | edge-triggered, or register `EPOLLOUT` only while output is pending |
| one `accept` per event on an edge-triggered listener | queued connections wait indefinitely | accept until `EAGAIN` |
| ignoring `EMFILE` from `accept` | a spinning loop | stop accepting until a descriptor is free |
| keying state by descriptor number after `close` | a new connection inherits the old one's events | generation counter or slot index in `epoll_event.data` |
| `EPOLLEXCLUSIVE` with `EPOLL_CTL_MOD` | `EINVAL` | set it once, at `EPOLL_CTL_ADD` |
| reading `errno` after an io_uring operation | `errno` is unrelated | the error is `-cqe->res` |
| recycling a provided buffer before the send that uses it completes | the kernel writes new data into it | recycle on the send's completion |
| treating a zero-copy send as done at the first CQE | the buffer is still referenced | wait for the `IORING_CQE_F_NOTIF` CQE |
| `DEFER_TASKRUN` and a thread that rarely waits | completions are delayed | call a wait function every loop turn |
| `SQPOLL` taken as free | a second core spins; contention if it shares a core with the application | pin it, measure with and without |
| assuming io_uring is available | `EPERM` in containers and on hardened hosts | probe, fall back |

## Sources

- Linux man-pages, man7.org: `epoll(7)`, `epoll_ctl(2)`, `epoll_wait(2)`, `accept(2)`, `send(2)`, `recv(2)`,
  `ioctl_eventpoll(2)` (`EPIOCSPARAMS`, Linux 6.9).
- FreeBSD manual: `kqueue(2)`.
- liburing 2.15 (github.com/axboe/liburing, tag `liburing-2.15`): `io_uring(7)`, `io_uring_setup(2)`,
  `io_uring_enter(2)`, `io_uring_register(2)`, `io_uring_prep_accept(3)`, `io_uring_prep_recv(3)`,
  `io_uring_prep_send(3)`, `io_uring_prep_send_zc(3)`, `io_uring_setup_buf_ring(3)`,
  `io_uring_buf_ring_add(3)`, `io_uring_register_buffers(3)`, `io_uring_register_files(3)`,
  `io_uring_register_ring_fd(3)`, `io_uring_register_napi(3)`, `src/include/liburing.h`, `CHANGELOG`
  (`io_uring_setup_buf_ring` added in liburing 2.4; absent from the 2.3 header).
- docs.kernel.org: `admin-guide/sysctl/kernel` (`io_uring_disabled`, `io_uring_group`),
  `networking/iou-zcrx`, `networking/napi`.
- docs.docker.com: "Seccomp security profiles for Docker".
- security.googleblog.com, 2023-06: "Learnings from kCTF VRP's 42 Linux kernel exploits submissions".
