# Log: `rust-async-io-networking` skill (new)

Date: 2026-11-27. Scope: `kit/.claude/skills/rust-async-io-networking/` (`SKILL.md`,
`NOTICE.md` and nine files under `references/`). The skill is new; nothing was imported. It
serves items 2, 21 and 27 and "Syscalls and context switches" of Part IV of the maintainer's
master guideline, Rust column.

## How the content was verified

- **Toolchain:** the Rust Playground, stable channel, rustc 1.100.0, edition 2024, debug
  mode; rustfmt and Clippy of that toolchain with default lints; Miri on the Playground's
  nightly with default settings. The Playground machine reported Linux 7.0.0 (x86-64), four
  CPUs, `kernel.io_uring_disabled` 0. Loopback TCP, UDP and multicast over the loopback
  interface work there, which is what allowed the socket and multicast programs to be run
  and not only compiled.
- **Crates as resolved by the Playground:** tokio 1.54.1, tokio-util 0.7.20, mio 1.2.4,
  socket2 0.6.5, libc 0.2.191, hdrhistogram 7.6.0, zerocopy 0.8.63, nom 8.0.0, winnow 1.0.5,
  pin-project-lite 0.2.17. Where the current release on crates.io is newer (mio 1.2.5,
  zerocopy 0.8.66, pin-project-lite 0.2.18) the text says so.
- **Published text is what was compiled.** Examples were written as files, formatted and
  checked one by one, and included into the references by a build script. After the last
  edit a second script extracted every `rust` block from the published files and sent each to
  `/format` (must come back unchanged), `/execute` and `/clippy`.
- **Web sources** were fetched with curl on 2026-11-27 and searched for the statements used.
  The Nasdaq specifications (TotalView-ITCH 5.0, MoldUDP64, SoupBinTCP), the FIX 4.4 field
  pages, QuickFIX `Message.h`, the strace and perf manual pages, `ibv_post_send(3)`, the
  libxdp README and the release tags of Aeron and SBE were read from copies fetched on
  2026-11-26 for the C++ kit's networking skill (same machine, same session). `tcp(7)`,
  `socket(7)`, `ip(7)`, `recvmmsg(2)`, `epoll(7)`, `io_uring(7)`, `vdso(7)`,
  `IP_MULTICAST_ALL(2const)`, `ibv_attach_mcast(3)` and the kernel documents for sysctl,
  NAPI, `MSG_ZEROCOPY`, timestamping and AF_XDP were fetched again on 2026-11-27.
- **Repository status** came from each repository's commit feed and page (the GitHub API was
  rate-limited): last commit date and the `isArchived` flag. None of the repositories checked
  is archived.
- **Books** were skimmed by a helper that returned topics and a list of suspect statements
  with line numbers; each statement reported below was then read in the book text and checked
  against a primary source by the author of this skill.

## Results: 23 Rust blocks

| File | Block | Run | Clippy | Miri |
|---|---|---|---|---|
| `async-internals.md` | 1 executor, `Sleep`, `YieldNow` | ok | clean | not needed (`forbid(unsafe_code)`) |
| | 2 pin projection by hand and with pin-project-lite | ok | clean | clean |
| | 3 future sizes | ok (debug and release give the same sizes) | clean | no `unsafe` |
| | 4 cancellation | ok | clean | no `unsafe` |
| | 5 `Send` across await | ok; the commented line was uncommented in a separate run and fails with the error quoted | clean | no `unsafe` |
| | 6 async closures and traits | ok; a separate probe confirmed E0038 for `dyn` with an `async fn` | clean | no `unsafe` |
| `tokio-runtime.md` | 1 builder and metrics | ok | clean | no `unsafe` |
| | 2 budget | ok: 78, 0, 0, 78 | clean | no `unsafe` |
| | 3 blocking | ok: 202 ms against 2 ms | clean | no `unsafe` |
| | 4 `select!` | ok (paused clock) | clean | no `unsafe` |
| | 5 back-pressure | ok (paused clock) | clean | no `unsafe` |
| | 6 shutdown | ok (loopback TCP) | clean | no `unsafe` |
| `thread-per-core-and-io-uring.md` | 1 mio echo | ok | clean | no `unsafe` |
| | 2 per-core runtimes with `SO_REUSEPORT` | ok | clean | stops: `setsockopt` option 0xf (`SO_REUSEPORT`) unsupported |
| | 3 io_uring multishot accept | **not compiled** (crate not on the Playground); parsed by rustfmt unchanged; every call checked against io-uring 0.7.16 on docs.rs | | |
| | 4 blocking against busy-poll receive | ok, debug and release | clean | no `unsafe` |
| `sockets.md` | 1 options with read-back | ok | clean | not run: same Miri limit |
| | 2 `recvmmsg` with timestamps | ok | clean | stops: `setsockopt` option 0x23 (`SO_TIMESTAMPNS`) unsupported |
| `multicast-market-data.md` | 1 A/B receiver | ok: 18 messages, 7 duplicates, gap (15, 2) | clean | no `unsafe` |
| `protocols-and-codecs.md` | 1 ITCH decoder | ok | clean | no `unsafe` |
| | 2 framing: by hand, nom, winnow | ok for every split of the stream | clean | no `unsafe` |
| | 3 FIX framer, iterator, encoder | ok | clean | no `unsafe` |
| `measuring-and-review.md` | 1 HDR histogram and coordinated omission | ok | clean | no `unsafe` |

22 blocks built, ran and are Clippy-clean; 1 is marked not compiled.

### Not compiled or not executed, and why

- **The io_uring example**: `io-uring` is not among the Playground's crates.
- **Everything in `kernel-bypass.md`**: no crate there is on the Playground, and each needs
  hardware, kernel features or privileges. The file contains no code.
- **`http-and-grpc.md`**: no code; method names were read from docs.rs.
- **Shell commands** (`strace`, `perf trace`, `perf stat`, `perf record`) in
  `measuring-and-review.md`: options checked against the manual pages; marked "not executed
  here".
- **Miri for the three programs with `libc` calls**: Miri does not model `SO_REUSEPORT`,
  `SO_TIMESTAMPNS` and other socket options, so it cannot reach the `unsafe` blocks. They
  were reviewed by hand and exercised by the real runs. This is stated in the files.
- **The latency numbers** in the busy-poll example and the watchdog gaps are single runs on a
  shared virtual machine; the files present them as method, not as results.

## Sources per file

| File | Primary sources |
|---|---|
| `async-internals.md` | std 1.100.0 documentation (`Future`, `Poll`, `Context`, `Waker`, `Wake`, `RawWaker`, `pin` module, `pin!`, `Unpin`, `AsyncFn`, `AsyncDrop`); Reference (await, closures, traits); release notes 1.51 to 1.100; Rust blog (1.75 async fn in traits, 1.85); Clippy lint list; docs.rs pin-project-lite, trait-variant |
| `tokio-runtime.md` | docs.rs tokio 1.54.1 (`runtime` module, `Builder`, `Runtime`, `RuntimeMetrics`, `LocalRuntime`, `task::coop`, `spawn_blocking`, `block_in_place`, `select!`, `sync::mpsc`, `sync::Mutex`, `time`, `AsyncFd`, `fs`, `#[tokio::main]`, `signal::unix::SignalKind`); tokio.rs blog (2019 scheduler, 2020 cooperative yielding) and topics; docs.rs tokio-util, tokio-metrics (`TaskMetrics`), console-subscriber |
| `thread-per-core-and-io-uring.md` | docs.rs mio 1.2.5, io-uring 0.7.16, monoio 0.2.4, glommio 0.9.0, compio 0.19.2, tokio-uring 0.5.0, smol, async-io; READMEs and commit feeds; `epoll(7)`, `epoll_ctl(2)`, `io_uring(7)`, `socket(7)`; kernel sysctl documentation |
| `sockets.md` | `tcp(7)`, `socket(7)`, `ip(7)`, `udp(7)`, `recvmmsg(2)`; kernel `napi`, `msg_zerocopy`, `timestamping`, `ip-sysctl`; docs.rs socket2 0.6.5, rustix 1.1.6; nix 0.32.0 source (docs.rs serves no built documentation for nix 0.32.0 or 0.31.4); std `Instant` |
| `multicast-market-data.md` | `ip(7)` and the `IP_*(2const)` pages; kernel `ip-sysctl`; docs.rs socket2; MoldUDP64 1.00 |
| `kernel-bypass.md` | crates.io API; READMEs and commit feeds; docs.rs for each crate; kernel `af_xdp`; DPDK release notes 25.03 to 26.11 and `rte_ethdev.h` API page; Aya book; bindgen FAQ; Reference "Linkage"; `ibv_post_send(3)`, `ibv_attach_mcast(3)` |
| `protocols-and-codecs.md` | docs.rs zerocopy 0.8.66, bytemuck 1.25.2, nom 8.0.0, winnow 1.0.5; TotalView-ITCH 5.0, MoldUDP64, SoupBinTCP; FIX 4.4 field definitions (OnixS dictionary pages) and QuickFIX `Message.h`; SBE README and specification; READMEs of the FIX and Aeron crates |
| `http-and-grpc.md` | docs.rs hyper 1.13.0, axum 0.8.9, tonic 0.14.9; crates.io API |
| `measuring-and-review.md` | `strace(1)`, `perf-trace(1)`, `perf-stat(1)`, `perf-list(1)`, `vdso(7)`; docs.rs hdrhistogram 7.6.0 |

## Errors found in the inputs

### Master guideline

- **"caps/dpdk-rs"** names two unrelated things. `caps` (0.5.6) is a Linux capabilities
  crate. `dpdk-rs` on crates.io is a placeholder (only version 0.0.0). No maintained DPDK
  binding was found: `capsule` 2021, `dpdk-sys` 2018.
- **"sbe-rust"** does not exist on crates.io. The crate `sbe` (0.0.3) is unrelated to the
  reference implementation. Rust support is a target of the official generator
  (`aeron-io/simple-binary-encoding`).
- **"ibverbs-rs"**: a crate of that name exists (0.4.1, 83 downloads in total) but is not the
  established binding, which is `ibverbs` (repository `jonhoo/rust-ibverbs`).
- **"fefix"**: last release 0.7.0 in October 2021; its README tells users not to use it in
  production. `hotfix` is actively released (0.13.0, 2026-09-12).
- **"tokio-uring (thread-per-core io_uring)"**, **"glommio"**: no release since 2024
  (tokio-uring 0.5.0 2024-05-27, glommio 0.9.0 2024-03-25). **"monoio"**: last release
  0.2.4 2024-08-20, though its repository (moved to `monoio-rs/monoio`) has commits to
  2026-10. `compio` is the actively released one.
- **"aeron-rs"** exists (0.1.8, 2025-01); the actively released binding is `rusteron`
  (0.3.3, 2026-11-26).
- `wasmtime` and `wasmer` (item 21) are WebAssembly runtimes, not async I/O runtimes; they
  are outside this skill's subject and were not covered.

### Skill pack

- `rust/rust-async-internals`: pins `console-subscriber = "0.3"` (current 0.5.0); calls
  `pin!` "unsafe" in a comment (it is a safe macro); its usage example declares
  `async fn main` with no runtime, which does not compile; its `select!` example calls
  `.fuse()`, which `tokio::select!` does not need and which requires the `futures` crate; the
  hand-written `Delay` spawns a new thread on every poll.
- `async-io/io-uring`: gives `kernel.io_uring_disabled` as "0=enabled, 1=disabled, 2=allow
  registered" and `io_uring_group` as applying "when disabled=2". The kernel document: 1
  restricts creation to `CAP_SYS_ADMIN` or the `io_uring_group` group, 2 disables it for all.
  Its multishot accept loop leaves the loop without marking the completion seen on the
  `break` path and never re-arms. Its Rust example uses `#[tokio_uring::main]`, which
  tokio-uring 0.5.0 does not document; the entry point is `tokio_uring::start`.
- `async-io/af-xdp`: includes `<bpf/xsk.h>`, removed from libbpf with 1.0 (the helpers are
  in libxdp); labels copy mode "(default)", while the kernel tries zero copy first and falls
  back.
- `hpc/rdma-verbs`: describes UC as "Multicast-like"; `ibv_attach_mcast(3)` allows only UD
  queue pairs to join multicast groups.
- `qemu/protocol-analysis` is about I2C, SPI and UART traces and has nothing for this skill.

### Books

- *Async Rust* (early release): describes `thread_keep_alive` as a time-out after which an
  overrunning blocking task is cancelled. Tokio documents it as the idle time after which a
  blocking-pool thread exits; a started `spawn_blocking` closure cannot be aborted. It also
  states that standard-library channels use a mutex around their buffer; since Rust 1.67 the
  implementation is crossbeam-channel's. Its examples use hyper 0.14 and mio 0.8 APIs.
- *Asynchronous Programming in Rust*: presents `EPOLLEXCLUSIVE` as the flag for several
  threads waiting on one epoll instance; `epoll_ctl(2)` defines it for several epoll
  instances attached to one descriptor. It says `PhantomPinned` is the only way to make a
  type `!Unpin`; containing a compiler-generated future does it too. It names async-std as a
  current runtime; async-std is discontinued. It says mio uses wepoll on Windows; the mio
  documentation lists I/O completion ports and does not mention wepoll (not investigated
  further).
- *Programming Rust* (2018): predates async/await; describes mio as delivering an event
  "whenever an asynchronous operation completes" (mio reports readiness) and Tokio as
  experimental.
- *Rust Web Programming* (third edition): explains the `'static` bound on a spawned future
  as "a lifetime of the entire program"; the bound means the future holds no shorter borrow.
  It describes `spawn_blocking` as taking a "blocking async task"; it takes a synchronous
  closure.
- *Rust Web Development with Rocket* and *Practical System Programming for Rust Developers*:
  crate versions throughout are of their time (Rocket 0.5 release candidates, tokio 1.16,
  signal-hook 0.1); nothing from them was carried into the skill beyond topic names.

## Findings worth the maintainer's attention

- **A future passed by value through a generic `async fn` is stored twice** on rustc
  1.100.0: 4098 bytes become 8197 and then 16395 with two wrapper layers (measured,
  `async-internals.md` section 4).
- **Tokio's budget is 128 operations in 1.54.1**, confirmed by measurement (10 000 messages,
  78 forced yields); the number is not documented API.
- **`LocalRuntime` and `#[tokio::main(flavor = "local")]` are stable in tokio 1.54.1**; the
  existing kit text (`advanced-rust-engineering/references/async-and-runtimes.md`) mentions
  only `LocalSet` for tasks that are not `Send`. Not an error there, but the coordinator may
  want a pointer added.
- **docs.rs has no built documentation for nix 0.32.0 or 0.31.4**; the source was read. nix
  0.31.4 was released three days after 0.32.0.
- **tonic's repository moved** to `grpc/grpc-rust`; monoio's to `monoio-rs/monoio`.
- **Miri on the Playground now models sockets partly** and stops at specific `setsockopt`
  options, not at socket creation.
- The multicast example binds UDP port 31001 on loopback; it is a fixed port because both
  feeds must share one.

## Left unconfirmed

- Whether accepted TCP sockets inherit `TCP_NODELAY` from the listener on Linux: not looked
  up; the text tells the reader to set it explicitly and makes no claim.
- How `SO_REUSEPORT` chooses a listener without an attached BPF program: `socket(7)` does not
  say; the text makes no claim beyond the manual page.
- Last-commit dates for `xdpilone`, `libbpf-rs`, `afxdp`, `rdma-sys`, `ibverbs-rs` and
  `fix-rs`: marked "not checked" in the tables; their release dates are given.
- Whether any Rust crate wraps ef_vi, TCPDirect or the XLIO extra API: none was verified, and
  the text says so.
- The book's statement about flume's internals (lock-free or not) was not checked; nothing in
  the skill depends on it.
- No performance claim of any crate's own README was reproduced or tested.

## Final revision (2026-12-07)

An independent second read of every file in the skill, start to end. Toolchain: the Rust
Playground, stable 1.100.1 (rustfmt 1.11.0, Clippy 0.1.100), Miri on nightly 1.102 with
`"aliasingModel": "stacked"` and `"tree"`. Crates as the Playground resolved them that day:
tokio 1.54.1, tokio-util 0.7.20, mio 1.2.5, socket2 0.6.5, libc 0.2.191, hdrhistogram 7.6.0,
zerocopy 0.8.66, nom 8.0.0, winnow 1.0.5, pin-project-lite 0.2.19 (versions read from the
registry paths in compiler messages, not only from the Playground's crate list).

### Errors found and fixed

- **`multicast-market-data.md`, the arbiter's full-store path (the bug the C++ kit had).**
  When the hold store was full, `declare_gap` resumed at the lowest *held* sequence number.
  A packet arriving inside the hole (below every held packet) was then reported lost as part
  of the gap and, when handled again, dropped as a duplicate. Shown by a probe before the
  fix: store full with packets 3 to 18, packet 2 arrives, the arbiter reported gap (1, 2) and
  counted one duplicate. Now `declare_gap(limit, now, handler)` resumes at the lowest
  sequence number in hand, held or just received (`fold(limit, u64::min)`); the same probe
  gives gap (1, 1) and delivers 2 to 18. Prose in sections 3 and 4 and a rule in `SKILL.md`
  state it.
- **`multicast-market-data.md`, malformed packets advanced the sequence silently.**
  `deliver` counted a packet with a bad block length as malformed but still set `next` past
  all its messages: the valid prefix was delivered, the rest was lost with no gap reported,
  and the other feed's intact copy was then dropped as a duplicate (probe: delivered `[1]`,
  `next` 3, one duplicate). Every block is now checked before the packet announces or
  delivers anything; a malformed packet is dropped whole and the copy fills its place. The
  design-point text ("a malformed packet is counted and dropped") is now true of the code.
- **`multicast-market-data.md`, the arbiter read the clock itself** (`Instant::now` in
  `declare_gap`) while the text said it is handed an `Instant`; it now uses the `now` passed
  in, which also made the time-out path testable.
- **Tests added to the multicast program** (`#[cfg(test)] mod tests`, run with `tests: true`):
  `full_store_never_reports_the_packet_in_hand_as_lost`,
  `full_store_reports_the_hole_and_holds_the_new_packet` (also the time-budget gap after it),
  `malformed_packet_is_dropped_whole_and_its_copy_fills_the_place`. The first and third fail
  on the old code (probes run against it) and all three pass on the new; the program's own
  run is unchanged (`packets: 18, duplicates: 7, held: 3, gaps: 1`, gap (15, 2)).
- **`multicast-market-data.md`: "UDP delivers each datagram at most once"** was wrong. RFC 8085
  section 3.3: "an application may receive multiple copies of the same UDP datagram". Now
  says UDP may lose, reorder and duplicate, with the quotation.
- **`multicast-market-data.md`, `rp_filter`**: "very often this" (an unsourced frequency)
  replaced by the modes and default as `ip-sysctl` states them (strict 1, loose 2, default 0,
  some distributions enable it at start-up).
- **`sockets.md`, kernel busy polling**: `net.core.busy_poll` was described as applying to
  `poll` and `select` only. The kernel `napi` document: it "will cause all epoll-based
  applications to busy poll when they call epoll_wait", and epoll busy polling needs all
  descriptors of the epoll context to share one NAPI ID. Both added; the Tokio bullet now
  says the system-wide sysctl is the only setting that reaches the runtime's epoll instance.
- **`sockets.md`, socket2 quotation**: "as close as possible to the system calls" is not in
  socket2's documentation. Replaced by its words: the type is meant "to mirror the raw
  semantics of sockets on platforms as closely as possible".
- **`thread-per-core-and-io-uring.md`, io_uring example**: the accept branch said "wrap the
  descriptor at once" in a comment and did not, leaking every accepted descriptor. It now
  takes ownership with `OwnedFd::from_raw_fd` under a `// SAFETY:` comment, and the error arm
  says what it means. The example was compiled (and is Clippy-clean) against a stub module
  that reproduces the io-uring 0.7.17 signatures from docs.rs (`IoUring::new`, `submission`,
  `completion`, `submit_and_wait`, the unsafe `SubmissionQueue::push` returning
  `Result<(), PushError>` with `PushError: Error`, `squeue::Entry::user_data`,
  `cqueue::Entry::{result, user_data, flags}`, `cqueue::more`, `opcode::AcceptMulti::new`,
  `types::Fd`). The real crate is not on the Playground.
- **`thread-per-core-and-io-uring.md`, busy-poll example**: the receiver computed
  `INTERVAL * sequence as u32` with `sequence` read from the datagram, a narrowing `as` on
  input (`security.md`). Both sides now use `due_at`, which converts with `u32::try_from`
  and uses `checked_mul` and `checked_add`. Re-run in release mode; the printed table is the
  new run (Block p50 6783 ns, max 1001983 ns; Spin p50 3767 ns, max 11735 ns), presented as
  before: one run on a shared machine, a method and not a result.
- **`thread-per-core-and-io-uring.md`, `let _ = echo_once(..)`** had no comment; one added.
- **`thread-per-core-and-io-uring.md`, "Container runtimes and hardened distributions
  restrict it"** was unsourced. Replaced by a checked fact: Docker's default seccomp profile
  (`moby/profiles`, `seccomp/default.json`, read today) has default action `SCMP_ACT_ERRNO`
  with errno 1 and no io_uring entries, so the calls fail with `EPERM` there.
- **`thread-per-core-and-io-uring.md`, hand-off from a hot thread into Tokio**: the text
  recommended `try_send` on a Tokio bounded channel without saying that the channel
  allocates blocks as it fills (FACTS-RUST, `tokio-runtime.md` section 8). Added, with the
  preallocated ring as the answer for a thread that must not allocate.
- **`async-internals.md`**: `let _ = self.run_queue.send(task)` in `Spawner::spawn` had no
  comment; one added.
- **`kernel-bypass.md`, DPDK bindings**: added that bindgen 0.73 can generate the C shim for
  `static` functions (`Builder::wrap_static_fns`, docs.rs), and that the shim makes each
  burst call out-of-line, which the bindgen FAQ warns about ("they tend to be hot").
- **`kernel-bypass.md`, vendor libraries**: "No Rust crate for them was verified" was stale.
  crates.io has `onload` 0.3.0 (2025-03-26), whose only module `binding` holds generated
  ef_vi declarations (`ef_driver_open`, `ef_eventq_wait`, `ef_vi_transmit`, read on docs.rs),
  and `vma_extra` 0.1.0 (2023-12-21), "libvma extra header binding"; nothing for TCPDirect or
  XLIO. The paragraph now says so.

### Versions and dates updated (crates.io and commit feeds, 2026-12-07)

io-uring 0.7.17 (2026-11-30, last commit 2026-11-30); compio 0.20.0-beta.2 (2026-12-01, last
commit 2026-12-07); polling 3.12.0; pin-project-lite 0.2.19 (2026-12-02); hyper 1.13.1
(2026-12-07); memchr 2.8.4 (2026-12-06); itoa 1.0.19; rusteron 0.3.6 (2026-12-03); libaeron-sys
1.54.3 (2026-11-28); last commits for aya (2026-12-07), libbpf-rs (2026-12-07), rust-ibverbs
(2026-12-02), sideway (2026-11-29). The "not checked" last-commit cells are filled: xdpilone
2026-04-30, libbpf-rs 2026-12-07, afxdp 2022-04-13, rdma-sys 2023-02-01, ibverbs-rs
2026-06-13; and fix-rs 2017-06-09 in `protocols-and-codecs.md`.

### Re-verified and found correct

- **Tokio 1.54.1** (docs.rs, read today): the scheduler description in the `runtime` module
  (256-task local queue, half moved on overflow, global-queue interval computed for about
  10 ms from `worker_mean_poll_time`, LIFO slot replaced and disabled after three uses in a
  row, budget not reset for it, not stealable, remote wakes to the global queue; current
  thread 31 and 61, no LIFO slot); the fairness guarantee; `worker_threads` from
  `available_parallelism` or `TOKIO_WORKER_THREADS`; builder defaults (512 blocking threads,
  10 s keep-alive, 2 MiB stack, event interval 61); `disable_lifo_slot` and the histograms
  behind `tokio_unstable`; `schedule-latency` is a real crate feature (unstable list in the
  crate docs) and `enable_metrics_schedule_latency_histogram` needs it; `enable_io_uring`
  needs the `io-uring` feature, which needs `tokio_unstable`; `tokio::fs` "uses
  spawn_blocking on all platforms"; `sleep` millisecond granularity; `AsyncFd`
  edge-triggered note; `spawn_blocking` not abortable and shutdown waiting "indefinitely";
  `block_in_place` panics on current-thread and suspends the rest of its task; `Mutex` FIFO;
  `select!` cancel-safety lists and "the random number generation of tokio::select! has a
  non-zero CPU cost"; `LocalRuntime` stable; which `RuntimeMetrics` are stable (and that
  three need 64-bit atomics, added).
- **A `std::sync::MutexGuard` held across `.await` fails at `tokio::spawn` on a
  current-thread runtime too**: compiled today; the error is "future cannot be sent between
  threads safely", required by the `F: Future + Send + 'static` bound of `tokio::spawn`.
  The skill says `spawn` needs `Send` on every flavour; consistent with
  `advanced-rust-engineering/references/async-and-runtimes.md`.
- **std 1.100.1**: `Future::poll` contract quotations; `Waker::clone_from` skips the clone
  when `will_wake`; `Waker::new` and `Waker::data` 1.83, `Waker::noop` 1.85, `AsyncFn*` in
  every edition's prelude 1.85, `pin!` 1.68 and its deref-coercion fix in 1.97 (RELEASES.md);
  `Instant` uses `CLOCK_MONOTONIC` on Unix; `spin_loop` wording.
- **Clippy 0.1.100** (the 1.100.0 lint list): `await_holding_lock` and
  `await_holding_refcell_ref` in `suspicious`, the documented false positive for
  `drop(guard)` (#6446); `large_futures` in `pedantic` with `future-size-threshold` 16384;
  `future_not_send` in `nursery`.
- **Manual pages and kernel documents** (read today): `tcp(7)` (TCP_NODELAY text, QUICKACK
  2.4.4 "not permanent", CORK 2.2 with a 200 ms ceiling, USER_TIMEOUT 2.6.37,
  `tcp_low_latency` obsolete since 4.14, `tcp_autocorking` and `tcp_slow_start_after_idle`
  enabled by default); `socket(7)` (SO_REUSEPORT 3.9 and its rules, SO_RCVBUF doubling,
  SO_RCVBUFFORCE 2.6.14, SO_BUSY_POLL 3.11 and `CAP_NET_ADMIN`, SO_INCOMING_CPU 3.19 and
  4.4, SO_RXQ_OVFL 2.6.33, SO_TIMESTAMPNS 2.6.22); `recvmmsg(2)` (2.6.33, MSG_WAITFORONE
  2.6.34, the "block forever" bug); `udp(7)` (UDP_SEGMENT 4.18, UDP_GRO 5.0); `epoll_ctl(2)`
  (EPOLLEXCLUSIVE 4.5); `io_uring(7)` (IORING_CQE_F_MORE); `strace(1)` ("A traced process
  runs more slowly", `-w`); `perf-trace(1)` (`-s`, `--call-graph`); `vdso(7)`; the
  `IP_MULTICAST_ALL` and `IP_MULTICAST_TTL` pages; kernel `msg_zerocopy` (10 KB, ENOBUFS,
  loopback always copies), `timestamping` (ts[0], ts[2], ts[1] no longer used), `ip-sysctl`
  (`SO_RCVBUF` disables autotuning, IGMP limits 20 and 10, `force_igmp_version`), sysctl
  `io_uring_disabled` and `io_uring_group`.
- **Crates**: socket2 0.6.5 function names and their `all`-feature gating; rustix 1.1.6
  sockopt list and `sendmmsg` only; nix 0.32.0 `sockopt.rs` at tag `v0.32.0` (TcpNoDelay,
  TcpCork, TcpUserTimeout, ReusePort, RcvBuf, SndBuf, RcvBufForce, ReceiveTimestampns,
  Timestamping, RxqOvfl; no QuickAck, BusyPoll, IncomingCpu or ZeroCopy) and the AArch64
  note in `socket/mod.rs`; io-uring 0.7.17 (`register_napi`, `register_probe`); mio 1.2.5
  Poll rules and EINTR; tokio-uring docs (kernel 5.10, `start`, explicit `close`); monoio,
  glommio (5.8, three rings, 512 KiB memlock), compio (MSRV policy, `console` feature),
  async-std (discontinued) READMEs; async-io's "async-io" thread; tonic `tcp_nodelay`
  "Enabled by default" and ignored with `serve_with_incoming`, window default 65,535,
  `load_shed` default off; hyper HTTP/1 `max_buf_size` ~400 kB, `pipeline_flush`
  experimental; axum `ListenerExt::tap_io`; hdrhistogram `record_correct` and
  `clone_correct` "mutually exclusive"; README quotations of hotfix, ferrumfix, rusteron,
  SBE, xsk-rs (docs.rs), xdpilone, aya, sideway, ibverbs; smoltcp README (IGMPv1 and v2, 4
  groups, window scaling, Nagle, delayed ACK, CUBIC and Reno, no SACK, no timestamps, IPv4
  options ignored); the Reference "Linkage" (musl targets static by default); DPDK release
  notes 25.03 to 26.11 (26.11 is out) contain no "Rust"; Aeron 1.54.3 and SBE 1.42.1 are
  the latest releases.

### Run today (stable 1.100.1)

| File | Blocks | Result |
|---|---|---|
| `async-internals.md` | 6 | all build, run, rustfmt-unchanged, Clippy-clean; sizes identical to the published table; block 2 (`unsafe` pin projection) clean under Miri, Stacked and Tree |
| `tokio-runtime.md` | 6 | all pass; budget 78/0/0/78; blocking 202 ms against 4 ms; `select!` 10 ticks; back-pressure output identical |
| `thread-per-core-and-io-uring.md` | 4 | 1, 2, 4 pass (4 also in release); 3 compiled against the stub; Miri on 2 still stops at `setsockopt` option 0xf (`SO_REUSEPORT`) |
| `sockets.md` | 2 | both pass with the published output; Miri still stops at options 0xf and 0x23; the control-message walk of block 2 ran clean under Miri (Stacked and Tree) in a harness that writes an `SCM_TIMESTAMPNS` message itself |
| `multicast-market-data.md` | 1 | program and its three tests pass; rustfmt-clean after one reformat; Clippy clean with and without tests |
| `protocols-and-codecs.md` | 3 | all pass |
| `measuring-and-review.md` | 1 | passes, same output |

Probe programs (not published): `MutexGuard` across `.await` with `tokio::spawn` on a
current-thread runtime (fails as stated); the two multicast bug probes against the old code.

### Open items from the first log, now closed

- `TCP_NODELAY` inheritance on accepted sockets: the skill makes no claim and tells the
  reader to set it on every accepted socket; nothing to verify.
- How `SO_REUSEPORT` picks a socket without BPF: `socket(7)` calls it only "the plain
  SO_REUSEPORT mechanism"; the skill says it is the kernel's choice and makes no other claim.
- Last-commit dates: all filled (above).
- ef_vi, TCPDirect, XLIO crates: searched; result written into `kernel-bypass.md` (above).
- flume internals: nothing in the skill depends on them; dropped from the open list.

Nothing in this skill is left unconfirmed.
