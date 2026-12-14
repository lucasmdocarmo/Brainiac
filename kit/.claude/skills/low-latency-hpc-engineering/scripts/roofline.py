#!/usr/bin/env python3
"""Roofline model: is this kernel compute-bound or memory-bound, and how far from the ceiling?

Standard library only.

  From per-element counts (the usual case when designing a kernel):
      python3 roofline.py --flops-per-element 2 --bytes-per-element 12 \
                          --peak-gflops 3500 --peak-gbs 600

  From totals measured in a profiler:
      python3 roofline.py --flops 4.2e11 --bytes 8.1e10 --seconds 0.31 \
                          --peak-gflops 3500 --peak-gbs 600

  With a named machine preset (vendor-specified ceilings; always prefer measured ones):
      python3 roofline.py --machine xeon-6980p --flops-per-element 2 --bytes-per-element 12

Measure your own ceilings rather than trusting specification pages:
  what the machine has : lscpu ; lscpu -C ; getconf -a | grep CACHE ;
                         /sys/devices/system/cpu/cpu0/cache/index*/ ; numactl --hardware
  bandwidth            : STREAM (https://www.cs.virginia.edu/stream/), or
                         likwid-bench -t stream -w S0:1GB:4   (socket domain 0, 1 GB, 4 threads)
  flops                : a tuned GEMM (BLAS) at large N; with LIKWID, a FLOPS group of your
                         processor (likwid-perfctr -a lists the groups)
  GPU                  : Nsight Compute's roofline sections (ncu --list-sets shows the sets)
"""

from __future__ import annotations

import argparse
import math
import sys

# Presets: (peak GFLOP/s in fp64, peak GB/s), each from a vendor specification page read on
# 2026-11-26. They are specified ceilings, not measurements: a real kernel on a real machine
# reaches less (clock under vector load, memory population, NUMA placement). Only machines whose
# vendor page could be fetched are listed. For any result you intend to report, pass
# --peak-gflops and --peak-gbs with values measured on the target machine.
#
# For another CPU, compute the two ceilings from its specification page:
#   peak GFLOP/s = cores x FMA units per core x fp64 lanes per vector x 2 (multiply and add) x GHz
#   peak GB/s    = memory channels x DIMM speed in MT/s x 8 bytes / 1000
MACHINES = {
    # Intel Xeon 6980P (Granite Rapids, launched Q3 2024). Intel product specification page,
    # ark.intel.com SKU 240777: 128 cores, 2 AVX-512 FMA units, base frequency 2.0 GHz,
    # 12 memory channels, DDR5-6400.
    #   128 x 2 x 8 x 2 x 2.0 GHz = 8192 GFLOP/s at the base clock; 12 x 6400 x 8 / 1000 = 614.4 GB/s
    "xeon-6980p": (8192.0, 614.4),
    # NVIDIA A100 80GB SXM. https://www.nvidia.com/en-us/data-center/a100/ specifications:
    # FP64 9.7 TFLOPS, GPU memory bandwidth 2,039 GB/s.
    "a100-80gb-sxm": (9700.0, 2039.0),
    # NVIDIA H100 SXM. https://www.nvidia.com/en-us/data-center/h100/ specifications:
    # FP64 34 teraFLOPS, GPU memory bandwidth 3.35 TB/s.
    "h100-sxm": (34000.0, 3350.0),
}


def human(x: float, unit: str) -> str:
    for scale, suffix in ((1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "K")):
        if abs(x) >= scale:
            return f"{x / scale:,.2f} {suffix}{unit}"
    return f"{x:,.3f} {unit}"


def ascii_roofline(peak_flops: float, peak_bw: float, ai: float,
                   achieved: float | None, width: int = 62, height: int = 16) -> str:
    """Log-log roofline sketch with the kernel's position marked."""
    ridge = peak_flops / peak_bw
    ai_lo = 10 ** math.floor(math.log10(min(ai, ridge) / 8))
    ai_hi = 10 ** math.ceil(math.log10(max(ai, ridge) * 8))
    perf_hi = peak_flops * 1.6
    perf_lo = min(peak_bw * ai_lo, (achieved or peak_flops)) / 4
    perf_lo = max(perf_lo, 1e-6)

    lx0, lx1 = math.log10(ai_lo), math.log10(ai_hi)
    ly0, ly1 = math.log10(perf_lo), math.log10(perf_hi)

    def col(x: float) -> int:
        return max(0, min(width - 1, round((math.log10(x) - lx0) / (lx1 - lx0) * (width - 1))))

    def row(y: float) -> int:
        return max(0, min(height - 1, round((ly1 - math.log10(max(y, perf_lo))) / (ly1 - ly0) * (height - 1))))

    grid = [[" "] * width for _ in range(height)]

    # the roof: min(peak_flops, bw * AI)
    for c in range(width):
        x = 10 ** (lx0 + (lx1 - lx0) * c / (width - 1))
        y = min(peak_flops, peak_bw * x)
        grid[row(y)][c] = "_" if y >= peak_flops * 0.999 else "/"

    # ridge point marker
    grid[row(peak_flops)][col(ridge)] = "+"

    # kernel position
    if achieved is not None:
        r, c = row(achieved), col(ai)
        grid[r][c] = "*"
    ceil_here = min(peak_flops, peak_bw * ai)
    grid[row(ceil_here)][col(ai)] = "o" if grid[row(ceil_here)][col(ai)] in (" ", "/", "_") else grid[row(ceil_here)][col(ai)]

    lines = ["   GFLOP/s"]
    for r, rowchars in enumerate(grid):
        y = 10 ** (ly1 - (ly1 - ly0) * r / (height - 1))
        lines.append(f"{y:>9.4g} |" + "".join(rowchars))
    lines.append(" " * 10 + "+" + "-" * width)
    lines.append(" " * 11 + f"{ai_lo:<.3g}" + " " * (width - 18) + f"{ai_hi:>.3g}  AI (FLOP/byte)")
    lines.append("           legend: '/' bandwidth roof   '_' compute roof   '+' ridge"
                 "   'o' this kernel's ceiling   '*' achieved")
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--machine", choices=sorted(MACHINES),
                    help="vendor-specified ceilings for one machine (see the comments in the script)")
    ap.add_argument("--peak-gflops", type=float, help="measured or spec peak GFLOP/s")
    ap.add_argument("--peak-gbs", type=float, help="measured or spec peak GB/s (STREAM preferred)")

    ap.add_argument("--flops-per-element", type=float, help="FLOPs per element processed")
    ap.add_argument("--bytes-per-element", type=float,
                    help="bytes moved from DRAM per element (count compulsory traffic, "
                         "including read-for-ownership on writes unless using streaming stores)")
    ap.add_argument("--elements", type=float, default=0.0, help="element count (for totals)")

    ap.add_argument("--flops", type=float, help="total FLOPs performed")
    ap.add_argument("--bytes", type=float, help="total bytes moved")
    ap.add_argument("--seconds", type=float, help="measured kernel wall time, to compute achieved")
    args = ap.parse_args()

    peak_flops = args.peak_gflops
    peak_bw = args.peak_gbs
    if args.machine:
        mf, mb = MACHINES[args.machine]
        peak_flops = peak_flops or mf
        peak_bw = peak_bw or mb
    if not peak_flops or not peak_bw:
        print("error: provide --peak-gflops and --peak-gbs, or --machine", file=sys.stderr)
        return 1

    given = {
        "--peak-gflops": peak_flops, "--peak-gbs": peak_bw,
        "--flops-per-element": args.flops_per_element,
        "--bytes-per-element": args.bytes_per_element,
        "--flops": args.flops, "--bytes": args.bytes, "--seconds": args.seconds,
    }
    for name, value in given.items():
        if value is not None and not (value > 0 and math.isfinite(value)):
            print(f"error: {name} must be a positive finite number", file=sys.stderr)
            return 1
    if args.elements < 0 or not math.isfinite(args.elements):
        print("error: --elements must be a non-negative finite number", file=sys.stderr)
        return 1

    if args.flops_per_element and args.bytes_per_element:
        ai = args.flops_per_element / args.bytes_per_element
        total_flops = args.flops_per_element * args.elements if args.elements else None
        total_bytes = args.bytes_per_element * args.elements if args.elements else None
    elif args.flops and args.bytes:
        ai = args.flops / args.bytes
        total_flops, total_bytes = args.flops, args.bytes
    else:
        print("error: provide either --flops-per-element and --bytes-per-element, "
              "or --flops and --bytes", file=sys.stderr)
        return 1

    ridge = peak_flops / peak_bw
    attainable = min(peak_flops, peak_bw * ai)
    bound = "COMPUTE" if ai >= ridge else "MEMORY"

    achieved = None
    if args.seconds and total_flops:
        achieved = total_flops / args.seconds / 1e9
    elif args.seconds:
        print("note: --seconds is ignored without a total: pass --elements with the per-element "
              "counts, or --flops and --bytes", file=sys.stderr)

    print("\n=== Roofline ===")
    if args.machine:
        print(f"  machine preset       {args.machine}  (vendor-specified ceiling, not a measurement)")
    print(f"  peak compute         {peak_flops:,.1f} GFLOP/s")
    print(f"  peak bandwidth       {peak_bw:,.1f} GB/s")
    print(f"  ridge point          {ridge:.3f} FLOP/byte "
          f"(kernels below this are memory-bound on this machine)")
    print(f"  kernel AI            {ai:.4f} FLOP/byte")
    print(f"  → {bound}-BOUND")
    print(f"  attainable           {attainable:,.1f} GFLOP/s "
          f"({attainable / peak_flops * 100:.1f}% of compute peak)")

    if total_bytes:
        print(f"  implied traffic      {human(total_bytes, 'B')}")
        min_time = total_bytes / (peak_bw * 1e9)
        print(f"  lower bound on time  {min_time * 1e3:.3f} ms (bandwidth) / "
              f"{(total_flops / (peak_flops * 1e9)) * 1e3:.3f} ms (compute)")

    if achieved is not None:
        eff = achieved / attainable * 100
        print(f"  achieved             {achieved:,.1f} GFLOP/s  "
              f"({eff:.1f}% of attainable, {achieved / peak_flops * 100:.1f}% of peak)")
        bw_used = total_bytes / args.seconds / 1e9 if total_bytes else None
        if bw_used:
            print(f"  achieved bandwidth   {bw_used:,.1f} GB/s "
                  f"({bw_used / peak_bw * 100:.1f}% of peak bandwidth)")
        if eff < 50:
            print("\n  The kernel is far below its own roof. Before changing the algorithm, look")
            print("  for: latency-bound access (too few independent misses in flight), poor")
            print("  vectorization, NUMA misplacement, or insufficient parallelism.")
        elif eff > 85:
            print("\n  The kernel is near its roof. Further speedup requires moving the roof:")
            print("  fewer bytes per element, a higher-bandwidth memory tier, or a different")
            print("  algorithm with higher arithmetic intensity.")

    print()
    print(ascii_roofline(peak_flops, peak_bw, ai, achieved))

    print("\n  What to do next:")
    if bound == "MEMORY":
        print("   - Reduce bytes/element: smaller types, SoA, compression, hot/cold splitting.")
        print("   - Reduce passes: fuse loops, block for L2 so data is reused before eviction.")
        print("   - For write-only streams, use non-temporal stores to avoid read-for-ownership:")
        print("     a fill then moves 1 line per line written instead of 2, a copy 2 instead of 3.")
        print("   - Vectorizing and adding threads will NOT help once bandwidth is saturated.")
    else:
        print("   - Vectorize (see references/simd-and-vectorization.md).")
        print("   - Break dependency chains with multiple accumulators.")
        print("   - Check port pressure and instruction mix; consider FMA and strength reduction.")
        print("   - On GPUs, check tensor-core utilization before hand-optimizing.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
