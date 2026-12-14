# Log: `rust-embedded-os-systems` skill (new)

Date: 2026-11-30. Scope: `kit/.claude/skills/rust-embedded-os-systems/` (`SKILL.md`,
`NOTICE.md` and ten files under `references/`). The skill is new; nothing was imported. It
serves items 3, 10, 13, 14, 18, 20, 21 (WebAssembly runtimes), 24, Part VII and "NUMA and
thread pinning" of Part IV of the maintainer's master guideline, Rust column (task R7 of
round 3).

## How the content was verified

- **Toolchains.** The Rust Playground, stable rustc 1.100.0 (Rust 1.100.1 was released on
  2026-11-27; the Playground and Compiler Explorer serve 1.100.0), edition 2024, with its
  rustfmt, Clippy (default lints) and Miri (nightly, default settings). The sandbox reported
  Linux 7.0, 4 CPUs, no capabilities, `RLIMIT_MEMLOCK` 8 MiB, `RLIMIT_RTPRIO` 0, cgroup v2
  files readable, `/proc/interrupts` empty. Compiler Explorer, compiler id `r11000`
  (rustc 1.100.0), `--edition=2024 -C opt-level=s --crate-type=lib --target=<target>` for
  `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `thumbv8m.main-none-eabihf` and
  `riscv32imc-unknown-none-elf`; `--print cfg` for target facts.
- **Crates as resolved by the Playground**: libc 0.2.191. The Playground's rustix 1.1.6 is
  built without its `thread`, `mm`, `time`, `event` and `process` features (a compile
  attempt failed with "the item is gated behind the `thread` feature"), so the Linux
  examples use libc and the rustix equivalents are named from docs.rs. embedded-hal is not
  on the Playground: the driver was compiled against a stand-in module reproducing
  embedded-hal 1.0.0's `i2c` signatures from docs.rs (`I2c`, `ErrorType`, `Error`,
  `ErrorKind`, `NoAcknowledgeSource`, `Operation`, `AddressMode`, the `&mut T` blanket
  impls); the stand-in is not published.
- **Published text is what was compiled.** Each example was written as a file, formatted
  with the Playground's rustfmt and checked; then a script extracted every `rust` block
  from the published reference files and sent each to `/format` (must come back
  unchanged) and, by kind, to `/execute` and `/clippy` (Linux programs), to tests,
  Clippy, Miri and two bare-metal targets (`no_std` libraries with host tests), or to three
  bare-metal targets and Clippy (`no_std` code without tests); blocks marked "not compiled"
  were format-checked only. Final pass: 13 blocks, all `fmt-ok`; results below.
- **Web sources** were fetched on 2026-11-30 with curl: primary pages and repository files
  named per file below; crate versions, dates, licences and MSRVs from the crates.io API;
  release data from the GitHub API until its unauthenticated limit ran out, then from
  repository Atom feeds and READMEs.
- **Facts the coordinator gave were re-confirmed** where the skill relies on them: Rust
  1.100.1 date (header only); the `isolcpus` deprecation line present in
  `kernel-parameters.txt` at v7.1 and gone at v7.2 and v7.3 (fetched at all three tags);
  the `sched_rt_runtime_us` wording in `sched-rt-group.rst` (7.3); PREEMPT_RT (Kconfig at
  7.3; `select ARCH_SUPPORTS_RT` in x86, arm64 and riscv at v6.12 and not at v6.11); `rtla`
  options (7.3 documentation); the Rust-in-kernel architecture list
  (`rust/arch-support.rst`, 7.3); Kubernetes 1.37 CPU, topology and memory manager facts;
  Slurm 26.11 binding options; eight namespace types (`namespaces(7)`); Docker's seccomp
  profile in `moby/profiles` (Docker's seccomp page links there); the sysctls that left
  sysctl in 5.13 (`sched_latency_ns` is in `kernel/sysctl.c` at v5.12 and in
  `kernel/sched/debug.c` at v5.13).
- **Books** were searched by keyword for their systems, embedded and WebAssembly passages,
  which were then read; findings are below.
- **The C++ kit's `cpp-os-kernel-tuning`** was read as a cross-check; every kernel and
  orchestration fact used here was fetched again from the primary source.

## Results: 13 Rust blocks

| File | Block | Result |
|---|---|---|
| `no-std-and-startup.md` | 1 panic handler with `PanicInfo::message` | built for `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `riscv32imc-unknown-none-elf`; Clippy clean (as a host library) |
| | 2 cortex-m-rt `main.rs` skeleton | **not compiled** (cortex-m-rt, cortex-m, panic-halt not available); items checked on docs.rs (`entry`, `Peripherals::take`, `asm::wfi`) |
| `interrupts-and-shared-state.md` | 1 `Reg` wrapper and DWT cycle counter | host tests ok (including wrap-around), Clippy clean, Miri clean; built for `thumbv6m`, `thumbv7em` and `thumbv8m.main-none-eabihf` |
| | 2 PRIMASK critical section, `IrqMutex` | built for `thumbv6m-none-eabi` and `thumbv7em-none-eabihf`; Cortex-M assembly, so no host run, Clippy or Miri |
| | 3 interrupt-to-main SPSC ring | host tests ok (two threads, 200 000 values in order; 200 under Miri), Clippy clean, Miri clean; built for `thumbv6m`, `thumbv7em`, `riscv32imc` |
| `hal-rtic-embassy.md` | 1 embedded-hal driver with fake-bus tests | with the stand-in: tests ok, Clippy clean, Miri clean, built for `thumbv6m` and `thumbv7em` |
| | 2 RTIC 2 skeleton | **not compiled** (rtic and a PAC not available); syntax from the RTIC 2 book, backend features from docs.rs rtic 2.4.0 |
| | 3 Embassy skeleton | **not compiled** (embassy-executor not available); items from docs.rs embassy-executor 0.10.0 and embassy-time 0.5.1, spawn form from the 0.10.0 changelog |
| `linux-threads-and-timers.md` | 1 placement check | run ok (output quoted), Clippy clean |
| | 2 hot-thread start-up | run ok (output quoted: pinning applied, `SCHED_FIFO` refused, `mlockall` refused with VmSize 69608 kB, 0 faults), Clippy clean |
| | 3 absolute-time periodic loop and timer slack | run ok (output quoted), Clippy clean |
| | 4 timerfd/eventfd/epoll housekeeping | run ok, Clippy clean (after replacing `% 1024 == 0` with `is_multiple_of`, Clippy `manual_is_multiple_of`) |
| `kernel-tuning.md` | 1 in-process noise monitor and PM QoS holder | run ok (output quoted), Clippy clean |

Separate verification runs (not published as blocks):

- `mlockall(MCL_CURRENT | MCL_FUTURE)` in a small process (VmRSS about 2 MiB) succeeded
  under the 8 MiB limit; then, with `MCL_FUTURE` in force, two threads with 2 MiB stacks
  raised VmLck by about 2 MiB each and the third spawn failed with "Resource temporarily
  unavailable (os error 11)". The kernel rule behind the published refusal was read in
  `mm/mlock.c` (v7.3): `MCL_CURRENT` proceeds only if `total_vm <= lock_limit` or the caller
  has `CAP_IPC_LOCK`.
- The CPU-list parser on `0-3,8-11`, an empty string, `5`, `3-1`, `a`, spaced and
  doubled-comma lists; the `/proc/interrupts` parser on a fixed three-row sample with an
  `ERR` row (the sandbox hides the file).
- rustc 1.100.0 `--print cfg`: `panic="abort"` for `thumbv6m-none-eabi`,
  `thumbv7em-none-eabihf`, `riscv32imc-unknown-none-elf`; `panic="unwind"` for
  `x86_64-unknown-linux-gnu`; no `target_has_atomic` on `thumbv6m` and `riscv32imc`;
  `target_has_atomic` 8/16/32/ptr on `thumbv7em` and `riscv32imac`; nightly shows
  `target_has_atomic_load_store` for `thumbv6m`; `target_feature="crt-static"` for
  `x86_64-unknown-linux-musl` and not for `-gnu`.
- `AtomicU32::fetch_add` on `thumbv6m-none-eabi` and `riscv32imc-unknown-none-elf`: error
  E0599 ("no method named `fetch_add` found for struct `Atomic<T>`"); fine on
  `thumbv7em-none-eabihf` and `riscv32imac-unknown-none-elf`.
- `i % 10`, `i % n` and `i & 15` at `opt-level=s`: `bl __aeabi_uidivmod` for both `%` forms
  on `thumbv6m-none-eabi`; `umull` reciprocal and `udiv`/`mls` on `thumbv7em-none-eabihf`;
  one `ands`/`and` for the mask on both. The ring's `pop`: `dmb sy` around the acquire load
  and release store on both Arm targets; `fence r, rw` and `fence rw, w` on `riscv32imc`.
- Edition 2024: `#[no_mangle]` and `#[link_section]` without `unsafe(...)` are errors
  ("unsafe attribute used without unsafe"); `&mut STATIC_MUT` is an error under the
  deny-by-default `static_mut_refs` lint; `&raw mut STATIC_MUT` compiles.
- Rust 1.100's never-type fallback: `let (low, high) = (a.parse().ok()?, b.parse().ok()?)`
  followed by `set.extend(low..=high)` failed with "`!: FromStr`"; annotating `usize`
  fixed it (release notes 1.100: "The never type fallback was changed to `!` on all
  editions").

### Not compiled or not executed, and why

- The three framework skeletons above: crates not on either service.
- Every shell command, boot parameter, sysctl, cgroup write, systemd setting, Dockerfile
  line, Docker option, Kubernetes manifest, Slurm command, probe-rs, QEMU and cyclictest
  invocation: checked against the tool's manual and marked "not executed here" (no
  privileges, hardware, kernel tree or cluster on the machine used).
- Rust for Linux, aya, libbpf-rs, scx, windows-drivers-rs, kvm-ioctls and wasmtime material
  is prose with names checked against the sources (kernel `samples/rust/rust_minimal.rs` at
  v7.3; docs.rs aya 0.16.0 `programs` and `maps`; kvm-ioctls 0.25.1 `Kvm::new`,
  `create_vm`, `unsafe set_user_memory_region`, `create_vcpu`, `run -> VcpuExit`; wasmtime
  51.0.0 `Config`, `Engine::precompile_module`, `unsafe Module::deserialize`,
  `PoolingAllocationConfig`).

## Sources per file

- `no-std-and-startup.md`: Reference "Runtime" (`global_allocator`), "Panic"
  (`panic_handler`, strategy), "Linkage" (`crt-static`); rustc book platform support
  (stable 1.100) and target pages `arm-none-eabi`, `thumbv6m-none-eabi`,
  `thumbv7m-none-eabi`, `thumbv7em-none-eabi`, `thumbv8m.base-none-eabi`,
  `thumbv8m.main-none-eabi`; `core::panic::PanicInfo` (`message` since 1.81.0),
  `alloc::alloc::handle_alloc_error`, `core::sync::atomic` ("Portability"); Rust release
  notes (doc.rust-lang.org/stable/releases.html: 1.98.0 Tier 2 promotions, 1.100.0
  `Allocator`); docs.rs cortex-m-rt 0.7.7, cortex-m 0.7.10 (`asm`, `Peripherals`,
  `SCB::sys_reset`), riscv-rt 0.18.0, riscv 0.16.1, heapless 0.9.4, static_cell 2.1.1,
  embedded-alloc 0.7.0 (and its crates.io dependencies `linked_list_allocator`, `rlsf`),
  rlsf 0.2.3, esp-hal 1.2.3; flip-link README; cargo-binutils README; Cargo book unstable
  reference (`panic-immediate-abort`); esp-rs book (toolchain page); crates.io for every
  version.
- `interrupts-and-shared-state.md`: `core::ptr::read_volatile`/`write_volatile` (1.100);
  release notes 1.90.0 and 1.100.0 (volatile); `core::sync::atomic`; docs.rs svd2rust 0.37.1
  (read/modify/write, `--atomics`), cortex-m 0.7.10 (`NVIC::set_priority`,
  `get_priority`, `unmask`, `DWT`, `interrupt::Mutex`), critical-section 1.2.0,
  portable-atomic 1.15.0, heapless 0.9.4 `spsc`, rp2040-hal 0.12.0, riscv 0.16.1
  `register::mcycle`; cortex-m sources `peripheral/mod.rs`, `dwt.rs`, `dcb.rs` (tag
  v0.7.7 and master); the Embedonomicon "DMA"; the RTIC 2 book (preface, app, software
  tasks).
- `hal-rtic-embassy.md`: docs.rs embedded-hal 1.0.0 (crate page, item list, `spi` module,
  `i2c::{I2c, ErrorType, Error, ErrorKind, NoAcknowledgeSource, Operation, AddressMode}`),
  embedded-hal-bus 0.3.0 `spi`, embassy-executor 0.10.0 (crate page, feature list,
  `Spawner`, `main`, `task`, `InterruptExecutor`, `SpawnError`) and its CHANGELOG at the
  `embassy-executor-v0.10.0` tag, embassy-time 0.5.1 (`Ticker`, `Duration`), esp-hal 1.2.3;
  the RTIC 2 book (preface, app, resources, hardware and software tasks, starting a
  project, target architectures) and docs.rs rtic 2.4.0 features; the embassy book; the
  esp-rs book toolchain page; Crossref record of Liu and Layland (J. ACM 20(1):46-61, 1973);
  crates.io for every HAL version.
- `embedded-tooling.md`: probe.rs documentation (installation, `probe-rs` tool page,
  debugger page, performance profiling); defmt book (introduction, setup, filtering,
  timestamps); docs.rs defmt-rtt 1.3.1 and embedded-test 0.7.3; QEMU documentation
  (Stellaris, MPS2/MPS3, STM32, RISC-V `virt`, invocation reference for
  `-semihosting-config` and `-icount`, TCG developer page: "QEMU is a dynamic translator");
  the Embedded Rust Book QEMU chapter; cargo-binutils README; crates.io.
- `linux-threads-and-timers.md`: man7.org `sched(7)`, `sched_setaffinity(2)`,
  `pthread_setaffinity_np(3)`, `pthread_setschedparam(3)`, `mlock(2)`, `getrlimit(2)`,
  `getrusage(2)`, `clock_nanosleep(2)`, `timerfd_create(2)`, `eventfd(2)`,
  `PR_SET_TIMERSLACK(2const)`, `PR_SET_THP_DISABLE(2const)`, `capabilities(7)`,
  `systemd.exec(5)` (systemd 262~devel copy); Linux 7.3 `mm/mlock.c`,
  `include/uapi/linux/capability.h`, `sched.h`, `prctl.h`, `cgroup-v2.rst`,
  `transhuge.rst`; `std::thread` ("Stack size"), `available_parallelism`, `JoinHandleExt`;
  docs.rs rustix 1.1.6 (`all.html`), libc 0.2.191, thread-priority 3.1.1, caps 0.5.6,
  core_affinity 0.8.3, windows-sys 0.61.2 (`SetThreadAffinityMask`, `SetThreadPriority`,
  `VirtualLock`); nix 0.32.0 sources (`sched.rs`, `sys/mman.rs`, `sys/timerfd.rs`,
  `sys/eventfd.rs`); Docker run reference (`--ulimit`).
- `kernel-tuning.md`: Linux 7.3 `admin-guide/cpu-isolation.rst`, `kernel-parameters.txt`
  (v7.1, v7.2, v7.3), `cgroup-v2.rst`, `scheduler/sched-rt-group.rst`,
  `core-api/real-time/theory.rst`, `power/pm_qos_interface.rst`, `admin-guide/pm/cpuidle.rst`,
  `admin-guide/mm/transhuge.rst`, `trace/osnoise-tracer.rst`, `tools/rtla/` (osnoise and
  timerlat pages and the common option files), `tools/perf/Documentation/perf-sched.txt`,
  `kernel/sched/deadline.c` (`sched_init_dl_servers`), `kernel/Kconfig.preempt`,
  `arch/{x86,arm64,riscv}/Kconfig` at v6.11 and v6.12; kernel.org `releases.json`; rt-tests
  `cyclictest.c` at tag v2.11 (and the older master branch, which lacks
  `--default-system`); irqbalance manual page (`misc/irqbalance.1`).
- `kernel-side-rust.md`: Linux `Documentation/rust/index.rst` (v6.18, v6.19, v7.0, v7.3),
  `arch-support.rst`, `quick-start.rst`, `process/changes.rst`,
  `scripts/min-tool-version.sh`, `scheduler/sched-ext.rst`, `samples/rust/` (Kconfig and
  `rust_minimal.rs`) and the in-tree driver files at v7.3; docs.rs aya 0.16.0 (crate,
  `programs`, `maps`) and the aya book; crates.io for aya, libbpf-rs, libbpf-cargo,
  libbpf-sys, scx_utils (and its dependencies), scx_rustland_core, wdk crates, x86_64,
  bootloader, bootimage; scx v1.1.5 `README.md`, `scheds/rust/README.md`,
  `scheds/experimental/README.md`, `rust/scx_rustsched/README.md`; windows-drivers-rs
  README; bootloader and bootimage READMEs; READMEs and commit feeds of Redox, Asterinas,
  Tock, Hubris, Hermit, Theseus; `capabilities(7)`.
- `virtualization-and-containers.md`: rust-vmm community and monorepo READMEs; GitHub API
  for rust-vmm/kvm (archived), Firecracker v1.18.0 and Cloud Hypervisor v55.0 releases;
  Firecracker README and `docs/prod-host-setup.md`; Cloud Hypervisor README and
  `docs/cpu.md`; crosvm book introduction; docs.rs kvm-ioctls 0.25.1; `namespaces(7)`,
  `proc_stat(5)`; Docker resource constraints, run reference, host network driver and
  seccomp pages; `moby/profiles` `seccomp/default.json`; distroless README and `base`/`cc`
  READMEs; Reference "Linkage"; platform support.
- `orchestration.md`: kubernetes.io releases page, CPU management policies, resource
  managers, topology manager, memory manager, pod QoS, huge pages, security context task
  page; Slurm 26.11 `srun` manual; KEDA 2.21 ScaledObject specification and "Scaling
  Deployments"; Terraform `LICENSE`; GitHub API for KEDA v2.21.1 and Terraform v1.17.2.
- `webassembly-runtimes.md`: docs.rs wasmtime 51.0.0 (`Config`, `Engine`, `Module`,
  `PoolingAllocationConfig`) and wasmer 7.5.0; platform support; release notes 1.100.0;
  Inside Rust blog "Sunsetting the rustwasm GitHub org"; crates.io for wasm-bindgen,
  wasm-pack, wasmi.
- `SKILL.md`: summaries of the files above.

## Errors found in the inputs

### Master guideline

- **Part VII, Docker `--ulimit memlock=-1`**: Docker's run reference documents
  `<type>=<soft>[:<hard>]` and says values go to the system call unconverted; `-1` as
  "unlimited" is not documented there. Not used; the skill names `LimitMEMLOCK=infinity`
  (documented in `systemd.exec(5)`) and `CAP_IPC_LOCK`.
- **Item 13, "irqbalance disabled (IRQ pinning)"**: not required on a machine booted with
  `isolcpus`/`nohz_full`: irqbalance's manual says it bans those CPUs by default. The
  skill gives both options.
- **Item 13, "C-states/P-states disabled, THP=never"** listed as settings to apply: the
  kernel documents each as a trade-off (`idle=poll` "somewhat drastic", can hurt
  single-thread performance on Intel; THP saves TLB misses). The skill presents them as
  measured options.
- **Item 20, "bootimage"** builds images for `bootloader` 0.9; `bootloader` 0.11 builds
  disk images from a build script and needs nightly (its README).
- **Item 14, windows-drivers-rs**: its README says "not yet recommended for production
  use"; stated.
- **Item 24, rust-vmm crates**: `rust-vmm/kvm` is archived; the code lives in the
  `rust-vmm/rust-vmm` monorepo.

### Skill pack

`rust/rust-no-std`:

- The `core`/`alloc`/`std` table puts `HashMap` in `alloc`; `alloc::collections` has
  `BinaryHeap`, `BTreeMap`, `BTreeSet`, `LinkedList` and `VecDeque` only.
- `[dev-dependencies] std = []`: the Cargo book's "Specifying Dependencies" gives a dependency
  as a version-requirement string or a table of keys; an empty array is neither, and the
  intent (std in tests) is met by `#![cfg_attr(not(test), no_std)]` alone.
- `panic-halt = "0.2"`, `panic-probe = "0.3"`: current 1.0.0 each. `probe-run` for on-target
  tests: superseded by `probe-rs run` and `embedded-test`.
- Heap at a hard-coded RAM address (`init_heap(0x20010000, 0x10000)`): nothing keeps the
  linker from placing `.bss` or the stack there; embedded-alloc's documentation uses a
  static array.
- "`talc`: fast, suited for embedded": no source; not used.

`embedded/embedded-rust` and its target reference:

- `defmt = "0.3"`, `defmt-rtt = "0.4"`, `panic-probe = "0.3"`: current 1.2.0, 1.3.1, 1.0.0.
- `embassy-executor` 0.5 with feature `arch-cortex-m`: current 0.10.0, whose feature is
  `platform-cortex-m`; since 0.10.0 the task function returns the spawn error.
- `riscv32gc-unknown-none-elf` and `avr-unknown-gnu-atmega328` are not in Rust 1.100's
  platform list (`avr-none` is).
- "`esp32c3-hal` (via esp-idf-hal)": `esp32c3-hal` was a bare-metal HAL (last release
  0.15.1, March 2024); `esp-hal` 1.x covers all ESP32 devices; `esp-idf-hal` is the
  ESP-IDF (`std`) HAL.
- The RTIC example's `rtic_monotonics::systick::Systick::delay` was not checked against
  rtic-monotonics 3.1.0 and is not used.
- `memory.x` shown in a `toml` block: it is a linker script.

`kernel-dev/rust-for-linux`: the tool minimums (rustc 1.85.0, 1.95 for powerpc, 1.96 for
s390; bindgen 0.71.1; LLVM 17.0.1) match `scripts/min-tool-version.sh` and `changes.rst` at
v7.3; the module example matches `samples/rust/rust_minimal.rs` at v7.3. "Stopped being
experimental in Linux 7.0 (April 2026)": the removal of "The Rust experiment" in 7.0 is
confirmed; the month was not checked and is not used.

`observability/ebpf-rust`: `aya-bpf` and `aya-tool` do not exist on crates.io (API: "does
not exist"); the kernel-side crate is `aya-ebpf` 0.3.0 (re-confirmed; also in the
debugging skill's log). The aya book still describes `aya-tool` and CO-RE relocations.

`observability/sched-ext`: scx "v1.1.4" is now v1.1.5 (2026-11-24). "Linux 7.1 added
per-cgroup sub-schedulers" and "scx_bpfland (Linux 6.16+)" were not checked and are not
used.

`kernel/kernel-internals`: `sysctl kernel.sched_latency_ns`, `sched_min_granularity_ns`,
`sched_wakeup_granularity_ns` left `kernel/sysctl.c` in 5.13 (present at v5.12, absent at
v5.13; the 5.13 `kernel/sched/debug.c` has them in debugfs); none is in the 7.3 sysctl
document.

`virtualization/containers-internals`: the namespace table lists seven types;
`namespaces(7)` lists eight (the time namespace, `CLONE_NEWTIME`, is missing). The Docker
default profile URL under `moby/moby/profiles` is stale; Docker's page links to
`moby/profiles`.

`qemu/qemu-embedded-simulation`: its STM32 machine names and "GPIO, DMA, and I2C are not
modeled" match the QEMU STM32 page; no error found in the parts used.

`baremetal/*`, `kernel/os-dev-scratch`, `virtualization/hypervisor-internals`: read for
their topic lists (C-oriented); no statement from them is used.

### Books

- **Programming WebAssembly with Rust** (Hoffman, 2019): "Every WebAssembly module has to
  have at least one function export": the core specification says of a module's lists
  "Each of the lists — and thus the entire module — may be empty". "The Raspberry Pi 1 is
  an ARM v6 device, while all newer ones are ARM v7": the Raspberry Pi documentation gives
  the BCM2837 (Pi 3) a "quad-core Arm Cortex A53 (Armv8)" cluster, and later boards
  Cortex-A72 and A76. It configures `~/.cargo/config`: Cargo still reads the extensionless
  name, but `config.toml` "is the preferred form" (since Cargo 1.39), and a repo's
  `.cargo/config.toml` is where the kit puts it. Its interpreter crate (`wasmi` 0.4) is at
  2.0.4 with a different API.
- **Game Development with Rust and WebAssembly** (Smith, 2022): the `rust-webpack-template`
  and the installer at `rustwasm.github.io` belong to the rustwasm organisation, archived
  after the 2025 announcement; `wasm-bindgen` and `wasm-pack` now live in the
  `wasm-bindgen` organisation (crates.io repository fields).
- **Practical System Programming for Rust Developers** (Eshwarla, 2020): its signal example
  uses `signal-hook` 0.1.16 (`signal_hook::SIGTERM`); 0.4.6 has the constants under
  `signal_hook::consts`, and the example's loop over `signals.pending()` spins without
  blocking (`forever()` blocks). "It is still early days for Rust to augment C as the
  kernel development language": Rust has been in mainline since 6.1, and the "experiment"
  label is gone since 7.0. `std::i8::MAX` is deprecated since Rust 1.99.0 ("Use `i8::MAX`
  instead").
- **Programming Rust** (Blandy and Orendorff, 2018): its description of `read_volatile` and
  `write_volatile` as C's volatile accesses is consistent with the current documentation;
  no error found in the passages used.

## Findings worth the maintainer's attention

- **Rust kit, `rust-memory-allocators/references/os-memory.md`** explains the Playground's
  `mlockall` refusal as "too low to lock the whole process". The precise rule (Linux 7.3
  `mm/mlock.c`): with `MCL_CURRENT` and without `CAP_IPC_LOCK`, the whole virtual size
  (`total_vm`) must fit `RLIMIT_MEMLOCK`, resident or not. A one-line addition there would
  match `linux-threads-and-timers.md`.
- **C++ kit, `cpp-os-kernel-tuning/references/orchestration.md`**: `prefer-align-cpus-by-uncorecache`
  is "GA in the 1.37 documentation" there; the 1.37 CPU management page lists it as "GA,
  visible by default (1.36 or higher)". The `DisableCPUQuotaWithExclusiveCPUs` gate it
  cites was not found on the two Kubernetes pages read for this skill (which simply say
  "CFS quota is not used" for exclusive CPUs); not wrong, not re-verified.
- **Clippy 1.100** flags `x % n == 0` (`manual_is_multiple_of`, default `style`); other
  examples in the kit may trip it.
- **Playground rustix** lacks most modules; examples elsewhere that need rustix's
  `thread`, `mm`, `time` or `event` modules cannot be compiled there.
- The coordinator updates `README.md`, `CHANGELOG.md`, `docs/roadmap.md` and the plugin
  metadata; whether the skill pack needs an entry in `THIRD-PARTY-NOTICES.md` is the
  coordinator's decision (no text or code was copied). `.claude/rules/hot-path.md` does not
  yet name this skill.

## Left unconfirmed

Nothing is stated as fact without a source. Deliberately left out because they could not
be confirmed today: any interrupt-latency or context-switch figure for specific cores or
kernels; the `probe-rs` GDB-server command line (the page's command did not render);
`rtic-monotonics` 3.1.0's API; whether Docker accepts `-1` for `--ulimit memlock`; macOS
thread pinning; the Raspberry Pi processor page on raspberrypi.com (blocked; the
documentation repository was used instead).

## Final revision (2026-12-07)

An independent second read of every file, start to end. Toolchains: the Rust Playground,
stable 1.100.1, rustfmt and Clippy 0.1.100, Miri on nightly 1.102 with
`"aliasingModel": "stacked"` and `"tree"`; Compiler Explorer, compiler `r11000` (rustc
1.100.0), `--edition=2024 -C opt-level=s --crate-type=lib --target=<target>`.

### Errors found and fixed

- **`virtualization-and-containers.md`, Docker's default seccomp profile.** The table said
  the default profile blocks `bpf` and `perf_event_open` outright. The profile
  (`moby/profiles`, `seccomp/default.json`, read today) allows `bpf` when the container has
  `CAP_BPF` and `perf_event_open` with `CAP_PERFMON` (both also with `CAP_SYS_ADMIN`); only
  the io_uring calls are refused whatever the capabilities. Docker's seccomp page lists the
  two as blocked because the default capability set lacks those capabilities. The row now
  says both, and that adding the capability is narrower than a custom profile.
- **`SKILL.md`**: "the Playground and Compiler Explorer serve 1.100.0" was stale; the
  Playground serves 1.100.1 (its `/meta/versions`, today). Corrected.
- **`kernel-side-rust.md`**: `aya-tool` is named as the binding generator without saying it
  is not on crates.io (the API answers "crate `aya-tool` does not exist"); the aya book
  installs it from the Git repository. Added, as the user's step.
- **`interrupts-and-shared-state.md`, portable-atomic**: added the documentation's warning
  that `unsafe-assume-single-core` "for multi-core systems is always unsound" and needs the
  privileged interrupt-masking instructions; the text gave the feature without its safety
  condition.

### Versions updated (crates.io and release feeds, 2026-12-07)

talc 5.2.0; embassy-time 0.5.2 and embassy-sync 0.9.0 (both released today; Ticker wording,
1 MHz default tick and the no-allocation primitives re-read on docs.rs); windows-sys and
windows 0.101.0 (2026-11-30; `SetThreadAffinityMask`, `SetThreadPriority`, `VirtualLock`
at the same paths); wasmtime 51.0.1 (52.0.0-rc.1 noted), wasmer 7.6.0 (MSRV 1.99; same
compilers and headless mode), wasmi 2.0.5; Kubernetes 1.37.3 (2026-11-25, with 1.38.0-rc.0 of
2026-12-04 noted); Terraform v1.17.3 (2026-12-02, from the release page).

### Re-verified and found correct

- **Compiler facts** (rustc 1.100.0 on Compiler Explorer): `--print cfg` for
  `thumbv6m-none-eabi` and `riscv32imc-unknown-none-elf` has no `target_has_atomic` (only
  `target_has_atomic_primitive_alignment`), `thumbv7em-none-eabihf` and
  `riscv32imac-unknown-none-elf` have 8, 16, 32 and ptr; `panic="abort"` on all four.
- **Release notes** (RELEASES.md): the Cortex-R and Cortex-A Thumb targets promoted to Tier 2
  in 1.98.0; volatile access to non-Rust memory including address 0 in 1.90.0; trapping
  allowed in 1.100.0; `wasm32-wasip3` Tier 2 in 1.100.0.
- **std 1.100.1** `read_volatile` wording (externally observable events, any address value,
  provenance irrelevant, "allowed to trap", not for inter-thread synchronisation, split "in
  some unspecified way").
- **Crate documentation**: cortex-m-rt 0.7.7 (32/240/480 vectors, `paint-stack` value
  `0xCCCC_CCCC`, `#[pre_init]` deprecated, the feature list); embedded-alloc 0.7.0 `init!`
  and the critical-section requirement; heapless 0.9.4 (no MSRV policy, "truly constant
  time", `spsc` needs atomic load/store or the portable-atomic feature); rlsf "constant
  time"; esp-hal 1.2 RAM placement options and defaults; critical-section 1.2.0's rules for
  libraries; portable-atomic 1.15.0 options; every crate version in the HAL, tooling, kernel-side, rust-vmm and container tables, plus Firecracker
  v1.18.0, Cloud Hypervisor v55.0, scx v1.1.5, youki 0.8.0 (all unchanged).
- **Linux**: `PR_SET_TIMERSLACK(2const)` (the list of affected calls, not applied to
  real-time threads, init's 50 µs inherited across `fork` and kept across `execve`);
  kernel.org's list (7.3 stable, 6.18 and 6.12 the newest long-term).
- **FACTS-RUST consistency**: `isolcpus` deprecation label up to 7.1; `sched_rt_runtime_us`
  and the fair server; `mlockall(MCL_CURRENT)` against `total_vm`; irqbalance and isolated
  CPUs; `core_cpus_list`; `prefer-align-cpus-by-uncorecache` GA from 1.36; edition-2024
  unsafe attributes and `static_mut_refs`; `-C panic=immediate-abort` nightly-only. All
  stated the same way here.

### Run today

| File | Block | Result |
|---|---|---|
| `no-std-and-startup.md` | 1 panic handler | built for `thumbv6m-none-eabi`, `thumbv7em-none-eabihf`, `riscv32imc-unknown-none-elf` (code 0); rustfmt unchanged; Clippy clean as a host library |
| | 2 cortex-m-rt skeleton | not compiled (crates absent), rustfmt unchanged |
| `interrupts-and-shared-state.md` | 1 `Reg` and cycle counter | tests pass; Clippy clean; Miri clean under Stacked and Tree; built for `thumbv6m`, `thumbv7em`, `thumbv8m.main-none-eabihf` |
| | 2 PRIMASK critical section | built for `thumbv6m-none-eabi` and `thumbv7em-none-eabihf`; rustfmt unchanged |
| | 3 interrupt-to-main ring | tests pass (200 000 values in order); Clippy clean; Miri clean under Stacked and Tree; built for `thumbv6m`, `thumbv7em`, `thumbv8m.main`, `riscv32imc` |
| `hal-rtic-embassy.md` | 1 embedded-hal driver | with the stand-in for embedded-hal 1.0.0's `i2c` module: tests pass, Clippy clean, Miri clean under Stacked and Tree, built for `thumbv6m` and `thumbv7em` |
| `linux-threads-and-timers.md` | 1 to 4 | all run in release mode with the published behaviour (refusals for `SCHED_FIFO` and `mlockall`, VmSize 69608 kB, 2052 kB locked by a default stack under `MCL_FUTURE`, timer slack moving the median from the 32-64 µs to the 8-16 µs bucket, three housekeeping ticks); Clippy clean; rustfmt unchanged. Block 2 showed one involuntary switch this time (zero before); the text now says so |
| `kernel-tuning.md` | noise monitor | runs, same shape of output; Clippy clean |

Nothing in this skill is left unconfirmed beyond the items already listed as deliberately
left out above.
