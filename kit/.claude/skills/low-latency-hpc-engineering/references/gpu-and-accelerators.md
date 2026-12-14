# GPUs and Accelerators

The GPU is a bandwidth machine with a latency-hiding execution model. Most GPU performance problems
are one of four things: not enough parallelism, uncoalesced memory access, divergence, or a host
that cannot keep the device fed.

This file has no compiled examples: nothing here could be built or run without a GPU toolchain.
API names, compiler options and tool options were checked on 2026-11-26 against NVIDIA's
documentation (CUDA Programming Guide 13.5, CUDA C++ Best Practices Guide, nvcc, Nsight Compute,
Nsight Systems, NCCL, nvidia-smi) and the ROCm documentation. Speedup factors and timings are not
given, because they depend on the device: measure on the target.

## Contents

1. The execution model in one page
2. Occupancy and latency hiding
3. Memory: coalescing, shared memory, bank conflicts
4. The GPU roofline
5. Kernel launch, streams, and CUDA graphs
6. Tensor cores and mixed precision
7. Host-device transfer and the PCIe/NVLink budget
8. Multi-GPU: NCCL and collective performance
9. Portability: CUDA, HIP, SYCL, Kokkos, stdpar
10. C++ and Rust on the GPU
11. Diagnosis workflow

---

## 1. The execution model in one page

```
grid ──► blocks (cooperative thread arrays) ──► warps (32 threads, NVIDIA) / wavefronts (AMD)
                    │                                    │
                    │ share: shared memory, __syncthreads│ execute in lockstep (SIMT)
                    ▼                                    ▼
             resident on one SM until complete     divergence ⇒ serialized execution of both paths
```

Key differences from a CPU that drive every decision:

- **Latency is hidden by parallelism, not caches.** An SM keeps many warps resident and switches
  between them from cycle to cycle. A memory access that takes hundreds of cycles costs nothing if
  other warps have work.
- **The scheduling quantum is a warp.** A branch that diverges within a warp executes both sides
  with inactive lanes masked. Divergence across warps is free; within a warp it is a direct
  multiplier on execution time.
- **Registers and shared memory are the scarce resources.** They are partitioned among resident
  blocks; using more per thread means fewer resident warps means less latency hiding.

CUDA 13.5 also documents a second, *tile* programming model (`__tile__` and `__tile_global__`
functions): the programmer writes per-block code that operates on tiles and the compiler maps the
operations onto the block's threads. Everything in this file describes the classic SIMT model.

## 2. Occupancy and latency hiding

Occupancy = resident warps / maximum resident warps per SM. It is a *means*, not a goal.

```
Limiters, in the order they usually bind:
  registers/thread   → nvcc --maxrregcount, __launch_bounds__ on the kernel, or restructure
                       to keep fewer values live
  shared memory/block→ smaller tiles, or dynamic shared memory sized at launch
  block size         → a multiple of the warp size (32); NVIDIA's Best Practices Guide gives
                       128 to 256 threads per block as the range to start experimenting in,
                       and at least 64
  blocks/SM limit    → hardware cap
```

Use the occupancy calculator (`cudaOccupancyMaxActiveBlocksPerMultiprocessor`, or Nsight Compute's
report) rather than guessing. Then remember the counter-intuitive part: **high occupancy is not
always faster**. A kernel with heavy instruction-level parallelism and many registers per thread can
outperform a high-occupancy version (V. Volkov, "Better Performance at Lower Occupancy", GPU
Technology Conference, 22 September 2010; the Best Practices Guide makes the same point about
instruction-level parallelism). Measure both.

The real question behind occupancy is: *is there enough work in flight to cover memory latency?*
Nsight Compute answers it with the "GPU Speed Of Light Throughput" section (achieved percentage of
the theoretical maximum for compute and for memory) and with sampled warp stall reasons: *long
scoreboard* is a warp waiting for the result of a local, global, surface or texture memory
operation; *MIO throttle* is a warp waiting for the memory input/output queue, which is busy with
shared-memory accesses, special math instructions or dynamic branches. Nsight Compute's own advice
is to look at stall reasons only when the schedulers fail to issue an instruction every cycle.

## 3. Memory: coalescing, shared memory, bank conflicts

**Coalescing** is the single most important GPU memory rule: threads within a warp should access
consecutive addresses so the hardware merges them into the fewest possible memory transactions.
The minimum transaction is larger than most element types, so an uncoalesced pattern moves data
the kernel never uses.

```
COALESCED    thread i accesses base + i * 4          → the warp's 32 words are adjacent: few
             (SoA layout, stride-1 in the fastest-varying index)       transactions, all bytes used

STRIDED      thread i accesses base + i * 64         → up to one transaction per thread, most
             (AoS layout with a large struct)          of each transferred but unused

RANDOM       thread i accesses base + idx[i] * 4     → worst case one transaction per thread
```

Nsight Compute reports the waste directly: compare requested with actual memory throughput (the
global memory load and store efficiency metrics in NVIDIA's Best Practices Guide).

Fixing coalescing is a layout change (AoS→SoA). Do it before anything else, and measure the gain.

**Shared memory** is on-chip, per-block memory that the program manages itself; an access is much
cheaper than one to global (device) memory. Its
classic uses: tile a matrix block, transpose without strided global access, and share data among
threads in a block. Its classic bug is **bank conflicts**:

```
32 banks; successive 32-bit words map to successive banks (CUDA Programming Guide 13.5). Threads
in a warp hitting different banks → served together. Threads hitting different words in the SAME
bank → a bank conflict: the accesses are serialized.
  float tile[32][32];  tile[threadIdx.x][threadIdx.y]     ← a warp walks a column: the 32
                                                            addresses are 32 words apart, one bank
  float tile[32][33];  ← the classic +1 padding fix: consecutive rows start one bank later
```

Also relevant: L2 is shared across the device; `__restrict__` on pointer parameters (supported
by nvcc) lets the compiler assume the pointers do not alias; and the device's memory bandwidth
(for example 2,039 GB/s on an A100 80GB SXM and 3.35 TB/s on an H100 SXM, from NVIDIA's product
specifications) is only approached by well-coalesced access.

## 4. The GPU roofline

Same model as the CPU, different constants, and it decides everything.

```
  Attainable GFLOP/s = min( peak GFLOP/s , AI × peak GB/s )

  AI (arithmetic intensity) = FLOPs performed / bytes moved from device memory

  Example, fp32 SAXPY (y = a*x + y):   2 FLOPs, 12 bytes  → AI = 0.167
     On a device with 60 TFLOP/s fp32 and 3 TB/s of memory bandwidth (round numbers of the
     size of an H100's fp32 peak and bandwidth): ridge point AI = 20
     0.167 ≪ 20 ⇒ hopelessly memory-bound. Peak achievable ≈ 0.167 × 3 TB/s = 500 GFLOP/s.
     Nothing about the arithmetic matters; only bytes.

  Example, fp16 dense GEMM with tensor cores: AI grows with tile size (O(n) reuse)
     ⇒ compute-bound, and the fix is tiling and tensor-core utilization, not memory.
```

Generate it empirically with **Nsight Compute**, whose roofline sections (for example
`SpeedOfLight_RooflineChart`, selected with `--section`) place the kernel on the chart. `scripts/roofline.py` computes the same thing from measured or spec numbers when the
tool is not available.

## 5. Kernel launch, streams, and CUDA graphs

- **Launch overhead**: each kernel placed into a stream costs host and driver work. For a kernel
  with a short run time this can be a significant fraction of the end-to-end time (CUDA
  Programming Guide, "CUDA Graphs"). Fuse kernels, or use CUDA Graphs.
- **Streams** give concurrency: independent kernels and transfers overlap. The default (legacy)
  stream is per context and synchronizes implicitly with other streams; compiling with
  `nvcc --default-stream per-thread` makes the default an ordinary per-thread stream that does not.
- **CUDA Graphs** define a workflow once (explicitly or by stream capture) and launch it
  repeatedly: the set-up cost is paid at instantiation, not per launch. This is the standard fix
  when Nsight Systems shows GPU idle gaps between short kernels (inference, iterative solvers).
- **Asynchronous copy + compute overlap** needs page-locked (pinned) host memory:
  `cudaMallocHost`, or `cudaHostAlloc` when flags are needed; free with `cudaFreeHost`.

```
Timeline pathology, and its name:
  GPU: [k][ gap ][k][ gap ][k]      ← launch-bound: fuse or graph it
  GPU: [====kernel====]  H2D: [====]  ← no overlap: use streams + pinned memory
  GPU: [k]        idle          [k]   ← host-bound: the CPU cannot produce work fast enough
```

Nsight Systems shows all three in one view; it is the correct first tool for any GPU job, before
touching a kernel.

## 6. Tensor cores and mixed precision

Matrix-multiply units (tensor cores on NVIDIA GPUs, AMX on Intel Xeon CPUs) deliver more throughput
than the vector units for the shapes they support (an H100 SXM is specified at 34 TFLOP/s fp64 and
67 TFLOP/s for fp64 on tensor cores) - but only when the data layout, tile sizes, and types match
their requirements.

Practical guidance:

- Use the vendor libraries (cuBLAS/cuBLASLt, CUTLASS, rocBLAS/hipBLASLt, cuDNN) before writing a
  kernel.
- Type choice: fp16/bf16 for training and inference where validated; fp8 on the parts that list
  it (the H100, for example). **bf16 rather than fp16** when dynamic range matters: it has the 8-bit
  exponent of fp32 and 8 bits of precision. TF32 runs fp32 data through the tensor cores with a
  10-bit mantissa (the precision of fp16) and the 8-bit exponent of fp32, on A100 and later;
  libraries may enable it by default, so state the reduced precision when recommending or
  measuring it.
- Alignment and shape: whether a library call takes the tensor-core path can depend on types and
  dimensions; check the library's documentation for the rule and confirm with the profiler.
- Verify utilization: Nsight Compute reports tensor-core pipe utilization. If it is near zero on a
  GEMM-heavy kernel, the library chose a non-tensor path - usually because of type, layout, or
  alignment.

## 7. Host-device transfer

```
PCIe 4.0 x16    16 GT/s x 16 lanes, 128b/130b: 31.5 GB/s raw per direction, less after protocol overhead
PCIe 5.0 x16    32 GT/s x 16 lanes: 63 GB/s raw per direction
NVLink          per GPU: 900 GB/s (4th generation, Hopper), 1,800 GB/s (5th generation),
                3,000 GB/s (6th generation); NVIDIA's NVLink specification table, read 2026-11-26
NVLink-C2C      coherent CPU↔CPU and CPU↔GPU link (900 GB/s between the two CPUs of a Grace
                CPU Superchip, per NVIDIA)
UALink 200G 1.0 200 Gb/s per lane, up to 1,024 accelerators in a pod (UALink Consortium
                specification; an open scale-up interconnect)
```

The rule: **transfer is usually the bottleneck for small problems and irrelevant for large ones.**
Compute the transfer time and the compute time separately before optimizing either. If
`bytes / PCIe_bandwidth > kernel_time`, the GPU is the wrong place for this operation unless the data
can stay resident across many kernels.

Techniques: pinned memory for async copies, `cudaMemcpyAsync` on a dedicated stream overlapped with
compute, unified/managed memory with `cudaMemPrefetchAsync` and `cudaMemAdvise` hints (convenient,
but page-fault-driven migration has a long tail - prefetch explicitly), and GPUDirect RDMA/Storage to
move data NIC↔GPU or NVMe↔GPU without staging through host memory.

## 8. Multi-GPU: NCCL and collective performance

```bash
# Always measure the fabric before blaming the model
./build/all_reduce_perf -b 8 -e 8G -f 2 -g 8  # nccl-tests: 8 B to 8 GiB, doubling, 8 GPUs
NCCL_DEBUG=INFO ./train                        # prints the topology and algorithm NCCL chose
NCCL_TOPO_DUMP_FILE=topo.xml ./train
nvidia-smi topo -m                             # NVLink vs PCIe vs SYS between every pair
```

What to look for:

- **Bus bandwidth (busbw), not algorithm bandwidth.** `busbw` normalizes for the collective's
  inherent data movement and is what you compare against the link's capability.
- **Small-message latency vs large-message bandwidth.** Ring algorithms are bandwidth-optimal and
  latency-poor; tree algorithms are the opposite. NCCL picks per size; `NCCL_ALGO` (NCCL 2.5 and
  later, a comma-separated list such as `Ring` or `Tree`) restricts the choice when the heuristic
  is wrong.
- **The slowest link determines the collective.** One GPU pair on PCIe in an otherwise NVLink system
  drags the whole all-reduce down. `nvidia-smi topo -m` finds it.
- **Overlap communication with computation.** Training frameworks group gradients into buckets
  so the all-reduce of finished layers runs while other layers still compute. If Nsight Systems
  shows NCCL and compute serialized, look at the framework's bucket and overlap settings.

For anything beyond a node, the interconnect and its congestion behaviour dominate: see
`parallel-and-distributed-hpc.md`.

## 9. Portability layers

| Layer | Character |
|---|---|
| **CUDA** | The reference. Best tooling, NVIDIA only. |
| **HIP / ROCm** | Near-source-compatible with CUDA; the HIPIFY tools (`hipify-clang`, `hipify-perl`) translate CUDA sources; AMD GPUs. |
| **SYCL / oneAPI (DPC++)** | Single-source C++, a Khronos standard (SYCL 2020); implementations target several backends, including OpenCL and CUDA. |
| **Kokkos / RAJA** | Performance-portability C++ layers (RAJA is developed at LLNL). Kokkos lists CUDA, HIP, SYCL, HPX, OpenMP and C++ threads as backends, so one source runs on CPUs and on NVIDIA, AMD and Intel GPUs. A common choice for a long-lived scientific code. |
| **OpenMP target offload / OpenACC** | Directive-based; lowest porting effort, ceiling below hand-written kernels. |
| **C++ stdpar** (C++17 parallel algorithms with `nvc++ -stdpar=gpu`) | Standard C++ algorithms offloaded; little control over placement and memory. |

Choose by lifetime and team: a kernel that will be rewritten next year should use CUDA; a simulation
code that must run on El Capitan (AMD Instinct accelerators), Aurora (Intel GPUs) and an NVIDIA
cluster should use Kokkos or SYCL; that diversity among the largest machines is why those layers
exist.

## 10. C++ and Rust on the GPU

C++ is the native language of every GPU toolchain. Rust's story is thinner but real:

| Approach | State |
|---|---|
| **`cudarc`, `cust`** | Rust wrappers over the CUDA driver API (`cudarc` also wraps NVRTC, cuBLAS, cuBLASLt, cuDNN, NCCL and others, each with a safe layer, a `Result` layer and raw bindings): launch kernels written in CUDA C++ or PTX from Rust. |
| **Rust CUDA / `rust-gpu`** | Compiling Rust itself for the GPU (Rust CUDA for NVIDIA devices, `rust-gpu` for graphics and compute shaders). Both READMEs describe the projects as early-stage and not production-ready (read 2026-11-26). |
| **`wgpu`** | A Rust graphics and compute API based on the WebGPU standard; runs on Vulkan, Metal, D3D12 and OpenGL. Portable, not aimed at HPC kernels. |
| **FFI to vendor libraries** | cuBLAS, cuDNN, NCCL via `extern "C"` - how most Rust ML infrastructure actually uses GPUs. |

The honest recommendation: write the kernel in CUDA/HIP C++ (or use a library), drive it from Rust
or C++ as the host language, and keep the FFI boundary narrow and typed.

## 11. Diagnosis workflow

```
1. Nsight Systems first, always.  nsys profile -t cuda,nvtx,osrt,mpi,nccl ./app
   (with `mpi`, add --mpi-impl=openmpi or --mpi-impl=mpich)
   Answers: is the GPU busy at all? gaps? overlap? host-bound? communication-bound?

2. Only if a specific kernel dominates: Nsight Compute.
   ncu --set full -k my_kernel ./app          # -k filters kernels by a regex on the name
   ncu --list-sets                            # the sets and sections this version offers
   Read in this order: (a) Memory vs Compute throughput %, (b) stall reasons,
   (c) coalescing/sector efficiency, (d) occupancy and its limiter.

3. Classify the kernel:
   memory throughput high, compute low   → memory-bound: layout, reuse, fewer bytes
   compute high, memory low              → compute-bound: better instructions, tensor cores
   both low                              → latency/occupancy problem or divergence
   both low + high stall on barriers     → load imbalance within the block

4. Multi-GPU: nccl-tests for the fabric ceiling, then nsys with --trace=nccl for overlap.

5. AMD equivalents: the ROCm profilers (rocprofv3 from ROCprofiler-SDK; ROCm Compute Profiler;
   ROCm Systems Profiler, the successor to Omnitrace). Intel: VTune's GPU Offload analysis.
```

A frequent finding is that the GPU is idle waiting on the host or on a transfer - which is why the
timeline tool comes first and the kernel profiler second.
