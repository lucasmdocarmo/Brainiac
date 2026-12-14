# Notice

This skill was written from scratch for Brainiac between 2026-11-27 and 2026-11-30. Its statements
come from primary documentation, listed at the end of each reference file (the Linux kernel's own
documentation and sources, the man-pages project, the manuals of rtla, rt-tests, cpupower, turbostat,
irqbalance and TuneD, Microsoft Learn, and the documentation and repositories of libbpf, scx, QEMU,
libvirt, Docker, distroless, Kubernetes, Multus, the SR-IOV device plugin and CNI, Slurm, KEDA,
Terraform, Boost.System and Abseil), and from programs written for it and compiled on GCC 16.2,
Clang 23.1 and MSVC 19.51. No sentence, table, listing or figure was copied from any of the works
below.

## Books consulted

Supplied by the maintainer as plain text and used as topic checklists: which subjects a treatment of
operating-system tuning for low latency and of deployment covers, and which pitfalls it names. The
sections named in the third column were read. Every fact in the skill was then taken from primary
documentation; statements in these books that primary sources contradict are recorded in the kit's
review log for this skill and are not repeated here.

| Title (as in the supplied file name) | Author and publisher, as shown in the text | Parts read |
|---|---|---|
| C++ Ultra Low Latency - Multi-threading and Hotpaths (C++ Low Latency: Multithreading and Hotpath Optimizations) | David Spuler; Aussie AI Labs, April 2025 | the core pinning section and its references |
| C++ Multithreading and Low-Level Optimizations (C++ Ultra-Low Latency: Multithreading and Low-Level Optimizations) | David Spuler; Aussie AI Labs, July 2025 | the sections on Linux core pinning and isolating Linux cores |
| C++ Software Architecture (Software Architecture with C++) | Adrian Ostrowski and Piotr Gaczkowski; Packt Publishing, 2021 | chapter 14 (Containers: base images, `scratch`, multi-stage builds, runtime libraries) and the static and dynamic linking part of chapter 10 |

## Skill pack consulted

`low-level-dev-skills` (MIT, "Copyright (c) 2026 chessMan"), folders `kernel/*`, `kernel-dev/*`,
`virtualization/*`, `qemu/*`, `observability/sched-ext`, `observability/ebpf` and `platform/*`. It was
used as a list of topics and of claims to check. No text or code from it is reproduced; the claims
found to be wrong or unconfirmable are recorded in the kit's review log for this skill.

## Master guideline

The maintainer's systems-programming guideline (items 13, 14, 18, 20 and 24, Part VII, and "NUMA and
thread pinning" in Part IV) set the list of topics and tools. Each tool it names for those items was
checked to exist and to be maintained, and versions are stated where the skill depends on them; where the skill
recommends something different from a guideline line (for example `madvise` before `never` for
transparent huge pages, or keeping irqbalance with its banned-CPU list), the reason is given next to
the recommendation.

## What differs from those inputs

- Every example is a complete program, compiled without warnings and, where the platform allows, run;
  the programs that need privileges show the path a program takes when it does not have them.
- No latency or speed-up figure is quoted from the inputs. Where the skill shows a number, it says
  which program produced it, on what machine and when, and why it does not transfer to the target.
- Kernel parameters, files and defaults are given with the kernel version they were read from, and
  version-dependent changes (the `isolcpus` deprecation note, the fair server, PREEMPT_RT, EEVDF) are
  dated from the kernel's own documentation and sources.
