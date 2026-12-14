# Log: cpp-os-kernel-tuning (new skill)

Written in two passes. A first pass (2026-11-27 and 2026-11-28) wrote the eight files under
`references/` listed in section 1 and was stopped before it wrote the rest; its working notes were
not available to the second pass. The second pass (2026-11-30) took the eight files over, re-checked
them against primary sources, recompiled every example, fixed what was wrong, and wrote
`references/orchestration.md`, `SKILL.md`, `NOTICE.md` and this log. Files:
`kit/.claude/skills/cpp-os-kernel-tuning/SKILL.md`, `NOTICE.md` and nine files under `references/`.

## 1. Files inherited and files written

| File | Written by | Second pass |
|---|---|---|
| `references/linux-cpu-isolation.md` | first pass | re-checked; no change needed |
| `references/linux-scheduling-and-realtime.md` | first pass | re-checked; one dating error fixed, return values checked in the example |
| `references/power-memory-firmware.md` | first pass | re-checked; no change needed |
| `references/thread-setup-cpp.md` | first pass | re-checked; return values checked in one example, outputs updated from new runs |
| `references/verifying-isolation.md` | first pass | re-checked; one description of a kernel sample corrected, one return value checked, a cross-reference given its path |
| `references/platforms-and-portability.md` | first pass | re-checked; Windows timer result completed with a second run |
| `references/virtualization-and-containers.md` | first pass | re-checked; no change needed (it already covers Docker's run options, so no Docker section was added elsewhere) |
| `references/kernel-side-programming.md` | first pass | re-checked; compile description made exact, Rust architecture list completed, a cross-reference given its path |
| `references/orchestration.md` | second pass | new: Kubernetes, Slurm, KEDA, Terraform, and a compiled placement check |
| `SKILL.md`, `NOTICE.md`, this log | second pass | new |

## 2. How it was checked

- Kernel documentation and sources were read at the tag named in each file, from
  raw.githubusercontent.com/torvalds/linux (v6.12 to v7.3) and from the first pass's saved copies of
  the 7.3 `Documentation/` tree, which were compared with the tag where a claim depended on them.
  kernel.org's `releases.json` (2026-11-30): 7.3.7 stable, 6.18.66 and 6.12.120 long-term, 7.4-rc5
  mainline.
- Manual pages: man7.org copies saved by the first pass (sched_setattr(2), getrlimit(2), mlock(2),
  mallopt(3), PR_SET_TIMERSLACK(2const), chrt(1) and others), the rtla manuals in the 7.3 tree, the
  rt-tests 2.11 release archive (`cyclictest.8`, `hwlatdetect.8`), `irqbalance.1`, TuneD profile
  files.
- Release versions and dates from the GitHub REST API (releases of libbpf, scx, Multus CNI, SR-IOV
  Network Device Plugin, SR-IOV CNI, KEDA, Terraform; repository data of SerenityOS and Haiku) and from
  the projects' own pages (Kubernetes release history, Haiku download page, Fuchsia's googlesource
  log).
- Examples were extracted from the published markdown and compiled through the Compiler Explorer
  API with a script that replaces nothing except where section 5 says so; the published code is the
  code that was compiled.

  | Name | Compiler | Flags |
  |---|---|---|
  | gcc | GCC 16.2 (`g162`) | `-std=c++20 -Wall -Wextra -Wpedantic -Werror -pthread -O2`, executed |
  | clang | Clang 23.1 (`clang2310`) | the same, executed |
  | msvc | MSVC 19.51 (`vcpp_v19_51_VS18_6_x64`) | `/std:c++20 /W4 /WX /permissive- /EHsc /O2`, executed |
  | asan | GCC 16.2 | `-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all` plus the gcc flags, executed |
  | tsan | Clang 23.1 | `-O1 -g -fsanitize=thread` plus the clang flags, executed |
  | bpf | BPF Clang 23.1 (`cbpfclang2310`), BPF GCC 16.2 (`cbpfg1620`) | `-O2 -g -Wall -Wextra -Werror`, compile only |

- Compiler Explorer's sandbox: Linux 7.0.0 (`uname` from a test program), two CPUs, no capabilities,
  no `/sys/devices/system/cpu/cpu<N>/topology` and no `/sys/devices/system/node`, a cgroup outside its
  cgroup namespace. Every example's privileged call therefore takes its failure path there.
- **No shell command, tuning setting, BPF program, kernel module, manifest, job script or Terraform
  configuration was executed or applied.** Each one was checked against the tool's manual or
  documentation and is marked "not executed here" in its file.

## 3. What was re-checked in the inherited files

The second pass read all eight files in full and re-checked the claims below against the sources
named; everything not listed was read against the first pass's saved primary sources where they
existed and found consistent.

| File | Re-checked (all confirmed unless section 4 lists a change) |
|---|---|
| `linux-cpu-isolation.md` | `isolcpus` flags and text at v7.3; the "Deprecated - use cpusets instead" line present at v6.12 and v7.1 and absent at v7.2 and v7.3 (kernel-parameters.txt at each tag); `cpu-isolation.rst` absent at v7.0, present at v7.1; `HK_TYPE_*` names (`core-api/housekeeping.rst`); `/sys/devices/system/cpu/housekeeping` dated Oct 2025 (ABI testing); cpuset partition values, "not delegatable", local and remote validity, poll notification, isolcpus CPUs only in isolated partitions (`cgroup-v2.rst`); `rcu_nocbs` without a list; the kernel's full example `nohz_full=7 irqaffinity=0-6 isolcpus=managed_irq,7 nosmt`; `nohz_full` constraints and its three costs, boot CPU forced out (kernel-parameters.txt); irqbalance `IRQBALANCE_BANNED_CPULIST` default and the deprecated mask variable (`irqbalance.1`); `watchdog_cpumask` and `timer_migration` defaults (`sysctl/kernel.rst`); `skew_tick`; `smt/control` values; `core_cpus_list` and its deprecated name; TuneD `latency-performance`, `network-latency`, `cpu-partitioning` values |
| `linux-scheduling-and-realtime.md` | EEVDF since 6.6 and completed in 6.12 (`sched-eevdf.rst`, kernelnewbies 6.6 and 6.12); slice request through `sched_setattr`; the real-time document's quote on `SCHED_OTHER`; fair server defaults 50 ms in 1000 ms and the debugfs paths (`kernel/sched/deadline.c` and `debug.c` at v6.12 and v7.3); the `ext_server` next to it in 7.3, detached until a BPF scheduler loads; `sched_rt_runtime_us` text (dated in section 4); deadline rules: no fork, root-domain affinity, `sched_yield`, `SCHED_FLAG_DL_OVERRUN`, `SCHED_FLAG_RECLAIM`, cgroup v2 `root` partition example (`sched-deadline.rst`); `sched_setattr(2)` errors; `struct sched_attr` layout; `preempt=lazy` absent at v6.12 and present at v6.13; `PREEMPT_RT` Kconfig and `ARCH_SUPPORTS_RT` in the 21 `arch/*/Kconfig` files of v7.3 (selected by x86, arm64, arm, riscv and loongarch only); `PREEMPT_RT` in `init/Makefile`; threaded handlers at `MAX_RT_PRIO / 2` = 50 (`real-time/theory.rst`); `compact_unevictable_allowed` default 0 on PREEMPT_RT; `RLIMIT_RTTIME` text; `chrt --ext` and `--deadline` (util-linux `chrt.1`) |
| `power-memory-firmware.md` | idle-state attributes, `disable` the only writable one, QoS through `/dev/cpu_dma_latency` and `pm_qos_resume_latency_us`, `idle=poll` quotes, `intel_idle.max_cstate=0` and `processor.max_cstate=0` meaning 1 (`cpuidle.rst`, `intel_idle.rst`, kernel-parameters.txt); swappiness range, default and the meaning of 0; `compaction_proactiveness`; `numa_balancing` values and the quote; khugepaged start condition and `PR_SET_THP_DISABLE` (`transhuge.rst`); `cyclictest --default-system` text |
| `thread-setup-cpp.md` | `sched_setaffinity(2)` inheritance, `EINVAL` conditions; `mlock(2)` on `MCL_FUTURE` failures, fork and execve; `mallopt(3)` return value; `cgroup-v2.rst` threaded controllers, the `CONFIG_RT_GROUP_SCHED` restriction, `cpu.max` default; `perf_event_paranoid` default 2 |
| `verifying-isolation.md` | rtla options and defaults (`-a` equivalences, `osnoise_trace.txt`, `-u` as default, `-k`, `--dma-latency`, FIFO:95 for rtla user threads and the timerlat kernel threads), the `osnoise top` columns, the `hwnoise` example; `hwlat` width and window defaults and "never in production"; `cyclictest` options from the manual's example, `--smi`, `-D`, `-a`, `-q`; the tracefs recipe and its sample output (`cpu-isolation.rst`) |
| `platforms-and-portability.md` | Microsoft Learn copies: processor groups since Windows 11 and Server 2022, `timeBeginPeriod` since Windows 10 2004 and Windows 11, `REALTIME_PRIORITY_CLASS` warning, `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` since Windows 10 1803, large pages nonpageable and `SeLockMemoryPrivilege`; Boost.System header-only since 1.69; Abseil `Lock()`/`Unlock()` deprecated in `mutex.h` |
| `virtualization-and-containers.md` | QEMU: `tcg` default accelerator, `-overcommit mem-lock` and `cpu-pm` texts (development documentation 11.1.92); libvirt `vcpusched` values, `nosharepages`, `locked`; Docker: `--cpus=1.5` equivalence, `--cpu-rt-runtime` requirements, host network "to optimize performance"; the default seccomp profile's rules for io_uring, `mbind`/`set_mempolicy`/`get_mempolicy`, `perf_event_open`, `bpf`, scheduling calls and `mlockall` (`default.json` parsed); distroless image contents and `cc/config.bzl` packages for debian13 |
| `kernel-side-programming.md` | libbpf 1.8.0 released 2026-10-05; scx 1.1.5 released 2026-11-24 and its four named schedulers present at that tag; verifier limits (`bpf_design_QA.rst`); kfunc stability; ring buffer design; `unprivileged_bpf_disabled` values; skeleton "recommended" (`libbpf_overview.rst`); `bpf_map__set_initial_value` size rule and `.rodata` lookup by real name (`libbpf.c`); `sched_switch` record fields at v7.3 (`include/trace/events/sched.h`); sched_ext summary, sysfs files and the seven listed options; toolchain minimums at 7.3 (`changes.rst`: GCC 8.1, Clang 17.0.1, rustc 1.85.0, bindgen 0.71.1); "The Rust experiment" section present at v6.19 and absent at v7.0; `arch-support.rst` at v7.3 |

### Sources of the files written in the second pass

- `references/orchestration.md`: the Sources section of the file (Kubernetes 1.37 pages, the Multus,
  SR-IOV device plugin and SR-IOV CNI READMEs, Slurm 26.11 `srun(1)` and the two CPU-management
  pages, KEDA 2.21 pages and scaler pages, Terraform and AWS provider pages, the AWS EC2 placement
  strategies page, the Linux 7.3 ABI and proc documents). The Kubernetes, Slurm, KEDA and distroless
  pages had been saved by the first pass on 2026-11-27 and 2026-11-28; the feature-gate page, the
  AWS pages, the Multus how-to, the SR-IOV READMEs and the KEDA scaler pages were fetched on
  2026-11-30.
- `SKILL.md`: built from the reference files; section 7 also from the Fuchsia documentation's kernel
  concept page and source listing (`zircon/kernel/kernel` in C++), the Haiku download page (R1/beta6,
  2026-08-26) and the GitHub repository data of Haiku and SerenityOS (language C++, commits on
  2026-11-30), which the master guideline's item 13 names.
- `NOTICE.md`: the title pages of the three books.

## 4. Changes made to the inherited files

| File | Was | Is now | Source |
|---|---|---|---|
| `linux-scheduling-and-realtime.md` section 4 | "Since the 6.18 documentation, the text for `sched_rt_runtime_us` reads ..." | "Since the 6.14 documentation ..." | `Documentation/scheduler/sched-rt-group.rst` at v6.12 to v6.18: the admission-control sentence first appears at v6.14 |
| same, Sources | "the same file at v6.12, v6.13, v6.18" | "the same file at v6.12 to v6.18, to date the admission-control sentence" | as above |
| same, first example | results of `getrlimit`, `pthread_getschedparam` and the `pthread_setschedparam` back to `SCHED_OTHER` ignored | each checked; the reset reports a failure with `strerror` | `.claude/rules/error-handling.md` ("never lose a failure") |
| `thread-setup-cpp.md` section 3 example | `mallopt` and `getrlimit` results ignored | both checked; a refused `mallopt` setting is reported | mallopt(3): returns 1 on success, 0 on error; kit error-handling rule |
| same, output text | "`RLIMIT_MEMLOCK` is about 1 GiB" | the two values seen (1019240448 and 1996161024 bytes) and a note that under AddressSanitizer `mallopt` is refused (observed in the asan run) | runs of 2026-11-30 |
| same, section 5 output text | "`RLIMIT_MEMLOCK 1013473280`" | "about 1 or 2 GB depending on the sandbox machine", plus `RLIMIT_STACK 8388608` | runs of 2026-11-30 |
| `verifying-isolation.md` section 5 | "An undisturbed CPU shows only the switch into the workload and the one out of it" | the document's sample shows the switch into the workload and, ten seconds later, the rescheduling interrupt that ends the run | `Documentation/admin-guide/cpu-isolation.rst` (7.3), the sample `trace.7` |
| same, second example | `prctl(PR_SET_TIMERSLACK, ...)` result ignored | checked and reported (`<cstring>` added) | PR_SET_TIMERSLACK(2const): 0 or -1 with `errno` |
| same, section 6 | "the profiling and observability skill of this kit covers HdrHistogram" | the path `.claude/skills/cpp-profiling-observability/references/latency-measurement.md` | the task's rule on in-repo paths |
| `platforms-and-portability.md` section 2 | one Windows run, "late by about a third of a millisecond each" | two runs (132.62 ms and 106.89 ms for 100 periods), late by 0.07 to 0.33 ms on average | MSVC 19.51 run of 2026-11-30 |
| `kernel-side-programming.md` section 2 | "with the package's `src` directory on the include path" | the exact flags used: `-isystem <libbpf>/src`, `-idirafter /usr/include`, `-idirafter /usr/include/x86_64-linux-gnu` | the recompilation: with `-I` BPF GCC fails on unused static helper pointers in libbpf's header and BPF Clang does not find `asm/types.h` |
| same, section 6 | "arm64 and arm (little endian)", s390 without condition | arm64 little endian, arm ARMv7 little endian, s390 with `CONFIG_EXPOLINE` disabled; powerpc selects `HAVE_RUST` in Kconfig without being listed in the document | `Documentation/rust/arch-support.rst`, `arch/powerpc/Kconfig`, `arch/s390/Kconfig` at v7.3 |
| same, introduction | "belong to the profiling and observability skill of this kit" | with the path `.claude/skills/cpp-profiling-observability/references/ebpf-and-tracing.md` | in-repo path rule |

## 5. What was compiled

All on 2026-11-30, from the published markdown. 13 C++ programs and 1 BPF C program.

| File | Blocks | gcc | clang | msvc | asan | tsan | Notes |
|---|---|---|---|---|---|---|---|
| `linux-scheduling-and-realtime.md` | 2 | run, clean | run, clean | | run, clean | block 2 run, clean | real-time calls refused with `EPERM` in the sandbox, as the text says |
| `thread-setup-cpp.md` | 5 | run, clean | run, clean | | run, clean | blocks 1 and 3 run, clean | outputs quoted in the file are from these runs |
| `verifying-isolation.md` | 2 | run, clean | run, clean | | run, clean | | |
| `platforms-and-portability.md` | 2 | run, clean (block 1 takes its non-Windows branch) | run, clean | both run, clean | block 2 run, clean | | block 2 with Boost 1.92 and Abseil 20260107.1 (run) and with Abseil 20260817.0 (compile only, as in the first pass, which reports that this build did not link there; not re-tried); MSVC has neither library there |
| `kernel-side-programming.md` | 1 BPF C, 1 C++ | loader compiled | loader compiled | | | | BPF program: compile only on BPF Clang 23.1 and BPF GCC 16.2; loader: compiled, not linked or run, against libbpf 1.2.2 headers (the newest on Compiler Explorer), includes spelled `<bpf.h>`, `<libbpf.h>`, `<bpf_helpers.h>` there because the package is the source tree |
| `orchestration.md` | 1 | run, clean | run, clean | | run, clean | | its list parser was also run on nine fixed inputs in a test harness under asan |

## 6. What was not compiled or not executed

- The BPF program was not loaded and the loader was not linked or run: both need a kernel with BPF
  privileges and an installed libbpf.
- No shell command in any file was run (they need root, a tuned host, rtla, perf, cyclictest, a
  hypervisor, Docker, a Kubernetes or Slurm cluster, or a cloud account).
- The YAML fragments (kubelet configuration and pod) and the Terraform fragment were checked field by
  field against the Kubernetes 1.37 kubelet configuration reference, the pod and huge-page pages,
  the Multus and SR-IOV READMEs, and the AWS provider's resource pages; they were not validated by a
  server.
- macOS was not verified and is left out.

## 7. Errors found in the inputs

### Skill pack (`low-level-dev-skills`)

- `kernel/kernel-internals`: lists `sysctl kernel.sched_latency_ns`, `kernel.sched_min_granularity_ns`
  and `kernel.sched_wakeup_granularity_ns` as the scheduler's tunables. They were removed from
  `kernel/sysctl.c` in Linux 5.13 (present at v5.12, absent at v5.13) and moved to debugfs; at v7.3 the
  scheduler's debugfs directory has `base_slice_ns` and none of the three (`kernel/sched/debug.c`).
- `virtualization/containers-internals`: its namespace table has seven types; namespaces(7) lists
  eight, including the time namespace. The URL it gives for Docker's default seccomp profile
  (`moby/moby` master, `profiles/seccomp/default.json`) returns 404; the profile is
  `seccomp/default.json` in the `moby/profiles` repository.
- `kernel-dev/rust-for-linux`: "rustc 1.85.0 (1.95 powerpc, 1.96 s390)". The 7.3 `changes.rst` gives
  1.85.0, and the lines of the 7.3 `arch/s390/Kconfig` and `arch/powerpc/Kconfig` that select
  `HAVE_RUST` carry no rustc version condition; the per-architecture versions could not be confirmed
  and were not carried over.
- `observability/sched-ext`: "scx_bpfland ... (Linux 6.16+)" could not be confirmed and was not
  carried over. Its Kconfig dependency comment is correct (`kernel/Kconfig.preempt` at v7.3).

### Books

- *C++ Low Latency: Multithreading and Hotpath Optimizations* (Spuler, April 2025), core pinning:
  pinning is said to give a thread higher priority, no context switches and guaranteed core
  availability. Pinning only restricts where the thread may run (sched_setaffinity(2)); it changes no
  priority and keeps nothing else off the CPU. Those need isolation and a real-time policy
  (`thread-setup-cpp.md` section 2 says so).
- *C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations* (Spuler, July 2025): pinning
  is said to need "adequate permissions"; a thread needs none to change its own affinity within its
  allowed CPUs (sched_setaffinity(2) `EPERM` applies to other processes). Isolation is described as
  "disabling interrupts"; interrupts are moved by affinity, not disabled. `nohz` is listed with
  `nohz_full` as an isolation parameter; `nohz=` is the dynamic-tick switch for idle CPUs, on by
  default (kernel-parameters.txt).
- *Software Architecture with C++* (Ostrowski and Gaczkowski, 2021), chapter 14: a `FROM scratch`
  image with a shell-form `CMD /bin/customer`. The shell form runs through a command shell (Dockerfile
  reference), which `scratch` does not contain; the exec form `CMD ["/bin/customer"]` is needed. The
  skill states the JSON-array rule for shell-less images.

### Master guideline

- Item 13 lists "irqbalance disabled", "C-states/P-states disabled" and "THP=never". The skill gives
  the narrower settings first with the reason (irqbalance already avoids isolated and `nohz_full`
  CPUs when its banned list is unset; idle states limited on the critical CPUs only; THP `madvise`
  before `never`).
- Item 13 lists `isolcpus` without its status; the skill dates the deprecation note (up to 7.1) and
  its replacement text (7.2 and later).
- Part VII, Terraform: "VPC/NIC/SR-IOV configuration". Only placement groups were verified (AWS
  provider and AWS documentation); configuring SR-IOV through Terraform was not verified and is not
  stated.
- Part VII, KEDA: the list names a cloud vendor's service bus; it is not named in the skill (the
  kit's checker rejects the vendor's name). Kafka, RabbitMQ, Prometheus and Redis lists scalers were
  confirmed in KEDA 2.21.

## 8. Left unconfirmed, and decisions for the coordinator

- Nothing in the skill is marked "unconfirmed": what could not be confirmed was left out (section 7).
- The first pass's notes were not available, so its own fetch list is known only from its saved
  files and from the Sources section of each file. The second pass re-checked the claims in section 3;
  for the rest it relied on those saved primary sources after reading them.
- For the root files (not touched here): list the skill in `README.md`, `CHANGELOG.md` and
  `docs/roadmap.md`; add the three books and the skill-pack folders of `NOTICE.md` to
  `THIRD-PARTY-NOTICES.md` if the coordinator records consulted works there.
- In other skills (not touched here): `low-latency-hpc-engineering/references/os-and-kernel-tuning.md`
  shows `isolcpus=domain,managed_irq,8-15` without the deprecation history or the cpuset
  alternative, and `schedulers-and-clusters.md` could point to `orchestration.md` of this skill for
  placement of a single latency-critical service; `advanced-cpp-engineering`,
  `low-latency-hpc-engineering` and `code-reviewer-cpp` could list this skill among their related
  skills. `.claude/rules/hot-path.md` already refers to this skill's `SKILL.md`, which now exists.
- `bash eng/check-kit.sh` on 2026-11-30 reported no problem in this skill's files; it reported one
  in another skill that was being written at the same time (`cpp-security-hardening` without a
  `SKILL.md`).

## Addendum (2026-11-30)

`orchestration.md`: the `prefer-align-cpus-by-uncorecache` row now says "GA, available from 1.36". The
kubernetes.io page "Control CPU Management Policies on the Node" lists it as "(GA, visible by default)
(1.36 or higher)". Found by the Rust kit's embedded/OS review.

## Final revision (2026-11-30)

Second, independent read of all eleven files, start to end. No merge-conflict markers, separator
lines or repeated paragraphs. The riskiest kernel claims were fetched again today from the kernel tree
at tag v7.3 (raw.githubusercontent.com) and `releases.json` (7.3.7 stable; 6.18.66, 6.12.120 and
older long-term series; 7.4-rc5 mainline: unchanged from the second pass).

### Changes

| File | Was | Is now | Source |
|---|---|---|---|
| `linux-scheduling-and-realtime.md`, section 7 | "Many low-latency trading systems run that design on a standard kernel." | removed | a frequency claim with no source |
| same, first example | `pthread_attr_destroy` and `pthread_join` results ignored | the destroy result is reported when nothing failed before it; a failed join is printed | `.claude/rules/error-handling.md`; coordinator's note on ignored return values |
| same, second example | `pthread_mutexattr_destroy`, `pthread_mutex_unlock`, `pthread_mutex_destroy` results ignored | the attribute's destroy result is checked (throws like the others); `unlock` and the destructor discard explicitly, with the reason (owner-only unlock cannot fail; a destructor cannot report `EBUSY`, which destroying a locked mutex already violates) | pthread_mutex_destroy(3p), pthread_mutex_unlock(3p); the kit's error-handling rule |
| `thread-setup-cpp.md`, section 2 example | comment "A CPU outside the allowed mask is refused with EINVAL, not silently ignored" next to a call with an empty mask | "A mask with no allowed, online CPU in it (here an empty one) is refused with EINVAL" | sched_setaffinity(2), `EINVAL`: no CPU that is online and permitted by the cpuset |
| same, section 4 example | `close`, `nanosleep`, `kill` results ignored | `close` failures reported (`perror`); `nanosleep` discarded with the reason (an early return only shortens the pause); a failed `kill` reported | close(2), nanosleep(2), kill(2) |
| same, section 5 example | `close` results ignored in `CpuLatencyRequest` | one `release()` that reports a failed close; `errno` of a failed write preserved for the caller | close(2) |
| `kernel-side-programming.md`, loader | `sleep(10)` result ignored | discarded explicitly (a signal only shortens the window) | sleep(3) |
| `platforms-and-portability.md`, Windows example | `QueryPerformanceFrequency`/`Counter`, `WaitForSingleObject`, `CloseHandle` results ignored; a failed `SetWaitableTimer` silent | QPC calls discarded with the reason (Microsoft Learn: they never fail on Windows XP and later); waits checked against `WAIT_OBJECT_0`; `CloseHandle` and `SetWaitableTimer` failures printed | Microsoft Learn, QueryPerformanceCounter and QueryPerformanceFrequency ("will always succeed"), WaitForSingleObject, CloseHandle |

No `assert` with a side effect exists in this skill (no `assert` at all).

### Re-verified and found correct

At v7.3: the `isolcpus` text (irreversible `domain` isolation, "Use cpusets for a dynamic
configuration", `nohz` equivalent to `nohz_full`, the `managed_irq` text) in `kernel-parameters.txt`;
`watchdog_cpumask` excluding `nohz_full` CPUs, `timer_migration` default 1,
`perf_event_paranoid` default 2 and its table, `io_uring_disabled` values (`sysctl/kernel.rst`);
`stat_interval` default 1 s (`sysctl/vm.rst`); `preempt=lazy` text; `tsc=nowatchdog` text;
`sched_rt_runtime_us` "only serves for admission control of deadline tasks" without
`CONFIG_RT_GROUP_SCHED` (`sched-rt-group.rst`); the fair server and ext server debugfs files
(`kernel/sched/debug.c`); `/sys/devices/system/cpu/housekeeping` dated Oct 2025 (ABI testing);
the `sched_switch` record layout used by the BPF program (`include/trace/events/sched.h`: `long
prev_state`, `TASK_COMM_LEN` arrays); GCC 8.1, Clang 17.0.1, rustc 1.85.0 and bindgen 0.71.1 minimums
(`process/changes.rst`); "bug reports from tainted kernels will often be ignored by developers"
(`tainted-kernels.rst`). Everything else was read against the sources the second pass lists and is
consistent with `FACTS.md` (isolcpus deprecation line up to 7.1, `isolcpus=domain` not undoable,
cpuset partitions for run-time changes, `thread_siblings_list` deprecated, `mlockall` and
`total_vm`, `io_uring_disabled`).

### Compiled on 2026-11-30

| Program | GCC 16.2 | Clang 23.1 | MSVC 19.51 | Sanitizers |
|---|---|---|---|---|
| real-time policy, three cases (changed) | run (`EPERM` paths) | run | | ASan+UBSan (GCC) clean |
| priority-inheritance mutex (changed) | run, counter 200000 | run | | ASan+UBSan (GCC), TSan (Clang) clean |
| affinity (changed) | run | run | | ASan+UBSan (GCC) clean |
| timerfd, eventfd, signalfd loop (changed) | run, 4 ticks, 3 wake-ups, signal 15 | run | | ASan+UBSan (GCC), TSan (Clang) clean |
| capabilities, limits, QoS holder (changed) | run | run | | ASan+UBSan (GCC) clean |
| mlockall and pre-faulting; lateness histogram; placement check (samples) | run | run | | |
| Windows example (changed) | run (non-Windows branch) | run | compiled and run: affinity set, 1 MiB locked, 100 periods in 106.68 ms | |
| portable `std::error_code` program (sample) | | | compiled and run, the three lines quoted in the file | |
| BPF loader (changed) | compiled against libbpf 1.2.2 headers (includes spelled as the package needs, as before), not linked | same | | |

Flags as in section 2 of this log.

### Disagreements found outside this skill (for the coordinator)

- `low-latency-hpc-engineering/references/os-and-kernel-tuning.md` section 3 keeps
  `kernel.sched_rt_runtime_us` at "950000 of every 1000000 µs, which leaves 5% for non-real-time
  tasks". On kernels built without `CONFIG_RT_GROUP_SCHED` the v7.3 `sched-rt-group.rst` says the
  value "only serves for admission control of deadline tasks" (wording since 6.14), and since 6.12 the
  fair server (50 ms in 1000 ms per CPU, `kernel/sched/deadline.c`) is what keeps fair-class tasks
  running (`linux-scheduling-and-realtime.md` section 4; FACTS.md). Not edited: outside this task's
  files.
- The same file, section 4: `systemctl stop irqbalance # otherwise it will undo your work`. The
  irqbalance manual page says that with `IRQBALANCE_BANNED_CPULIST` unset it already avoids isolated
  and `nohz_full` CPUs (`linux-cpu-isolation.md` section 3); stopping it is one option, not the only
  one. Section 11's comment says the bpftrace line "records ustack()" while the line prints
  `kstack`.
