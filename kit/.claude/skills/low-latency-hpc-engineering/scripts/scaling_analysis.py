#!/usr/bin/env python3
"""Fit scaling models to measured points and predict where scaling stops paying.

Standard library only. Input is a file (or stdin) of "concurrency,throughput" pairs, one per
line; '#' comments and blank lines ignored. Concurrency is threads, cores, ranks, or nodes.
Throughput can be any consistent unit (ops/s, GFLOP/s, images/s) or use --latency to supply
times instead, which are inverted internally.

  python3 scaling_analysis.py points.csv
  printf '1,100\\n2,190\\n4,350\\n8,600\\n16,820\\n32,900\\n64,850\\n' | python3 scaling_analysis.py -

Models fitted:
  Amdahl     S(N) = 1 / (s + (1-s)/N)              strong scaling, fixed problem size
  Gustafson  S(N) = s + (1-s)N                     weak scaling, problem grows with N
  USL        X(N) = lambda*N / (1 + sigma(N-1) + kappa*N(N-1))
             sigma = contention (serialization), kappa = coherency (crosstalk, O(N^2))
             kappa > 0 means throughput PEAKS and then DECLINES — the retrograde behaviour
             that Amdahl cannot express and that real systems exhibit.
"""

from __future__ import annotations

import argparse
import math
import sys
from typing import List, Sequence, Tuple

Point = Tuple[float, float]  # (N, throughput)


def read_points(path: str, latency: bool) -> List[Point]:
    import io
    import os

    # Three input forms, in order of preference:
    #   -                       read stdin
    #   an existing file path   read the file
    #   "1,1000 2,1920 ..."     inline pairs, so a sweep can be pasted straight in
    if path == "-":
        stream: object = sys.stdin
    elif os.path.exists(path):
        stream = open(path, "r", encoding="utf-8")
    elif "," in path or len(path.split()) >= 2:
        stream = io.StringIO("\n".join(path.replace(";", " ").split()))
    else:
        raise SystemExit(
            f"error: {path!r} is not a file, not '-', and does not look like inline data.\n"
            "  Inline form:  scaling_analysis.py \"1,1000 2,1920 4,3500 8,5600\"\n"
            "  File form:    one 'N throughput' pair per line."
        )
    try:
        pts: List[Point] = []
        for lineno, raw in enumerate(stream, 1):
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            parts = [p for p in line.replace(",", " ").split() if p]
            if len(parts) < 2:
                print(f"warning: line {lineno}: need two values", file=sys.stderr)
                continue
            try:
                n, v = float(parts[0]), float(parts[1])
            except ValueError:
                print(f"warning: line {lineno}: not numeric: {line!r}", file=sys.stderr)
                continue
            if not (math.isfinite(n) and math.isfinite(v)) or n < 1 or v <= 0:
                print(f"warning: line {lineno}: need N >= 1 and a value > 0", file=sys.stderr)
                continue
            pts.append((n, 1.0 / v if latency else v))
        return sorted(pts)
    finally:
        if stream is not sys.stdin and hasattr(stream, "close"):
            stream.close()


def linear_regression(xs: Sequence[float], ys: Sequence[float]) -> Tuple[float, float, float]:
    """Ordinary least squares. Returns (slope, intercept, r_squared)."""
    n = len(xs)
    if n < 2:
        return (float("nan"), float("nan"), float("nan"))
    mx, my = sum(xs) / n, sum(ys) / n
    sxx = sum((x - mx) ** 2 for x in xs)
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    if sxx == 0:
        return (float("nan"), float("nan"), float("nan"))
    slope = sxy / sxx
    intercept = my - slope * mx
    ss_tot = sum((y - my) ** 2 for y in ys)
    ss_res = sum((y - (slope * x + intercept)) ** 2 for x, y in zip(xs, ys))
    r2 = 1 - ss_res / ss_tot if ss_tot > 0 else float("nan")
    return (slope, intercept, r2)


def amdahl(s: float, n: float) -> float:
    """Amdahl speedup over one worker: S(N) = 1 / (s + (1-s)/N)."""
    return 1.0 / (s + (1 - s) / n)


def gustafson(s: float, n: float) -> float:
    """Gustafson scaled speedup over one worker: S(N) = s + (1-s)N."""
    return s + (1 - s) * n


def fit_serial_fraction(model, speedups: Sequence[Point], base_n: float) -> Tuple[float, float]:
    """Least-squares fit of the serial fraction s of `model`; returns (s, rmse).

    `speedups` are relative to the smallest measured N (`base_n`), which need not be 1, so the
    prediction compared with each point is model(s, N) / model(s, base_n). The search is a
    ternary search on s in (0, 1): for both models every prediction falls monotonically as s
    grows, which makes the error unimodal for data that follows the model.
    """
    def rmse(s: float) -> float:
        err = 0.0
        for n, sp in speedups:
            pred = model(s, n) / model(s, base_n)
            err += (pred - sp) ** 2
        return math.sqrt(err / len(speedups))

    lo, hi = 1e-6, 0.999999
    for _ in range(80):
        m1 = lo + (hi - lo) / 3
        m2 = hi - (hi - lo) / 3
        if rmse(m1) < rmse(m2):
            hi = m2
        else:
            lo = m1
    best_s = (lo + hi) / 2
    return (best_s, rmse(best_s))


def fit_amdahl(speedups: Sequence[Point], base_n: float = 1.0) -> Tuple[float, float]:
    return fit_serial_fraction(amdahl, speedups, base_n)


def fit_gustafson(speedups: Sequence[Point], base_n: float = 1.0) -> Tuple[float, float]:
    return fit_serial_fraction(gustafson, speedups, base_n)


def fit_usl(points: Sequence[Point]) -> Tuple[float, float, float, float]:
    """Fit USL by linearizing.

    C(N) = X(N)/X(1) = N / (1 + sigma(N-1) + kappa*N(N-1))
    ⇒ N/C(N) - 1 = (N-1)(sigma + kappa*N)
    ⇒ y := (N/C(N) - 1)/(N-1) = sigma + kappa*N     for N > 1  → simple linear regression.

    Returns (lambda, sigma, kappa, rmse) with lambda = X(1). When the smallest measured N is not
    1, X(1) is approximated by X(N_min)/N_min, which ignores the contention already present at
    N_min and therefore underestimates lambda; measure N = 1 when you can. The linearization
    divides by (N-1), so noise in the small-N points weighs more than noise in the large-N ones.
    """
    x1 = points[0][1] / points[0][0] if points[0][0] != 1 else points[0][1]
    lam = x1
    xs, ys = [], []
    for n, x in points:
        if n <= 1:
            continue
        c = x / lam
        if c <= 0:
            continue
        y = (n / c - 1.0) / (n - 1.0)
        xs.append(n)
        ys.append(y)
    if len(xs) < 2:
        return (lam, float("nan"), float("nan"), float("nan"))
    kappa, sigma, _ = linear_regression(xs, ys)
    kappa = max(kappa, 0.0)
    sigma = max(sigma, 0.0)

    err = 0.0
    for n, x in points:
        pred = lam * n / (1 + sigma * (n - 1) + kappa * n * (n - 1))
        err += (pred - x) ** 2
    return (lam, sigma, kappa, math.sqrt(err / len(points)))


def usl_predict(lam: float, sigma: float, kappa: float, n: float) -> float:
    return lam * n / (1 + sigma * (n - 1) + kappa * n * (n - 1))


def plot(points: Sequence[Point], lam: float, sigma: float, kappa: float,
         width: int = 58, height: int = 15) -> str:
    n_max = max(n for n, _ in points)
    n_plot = n_max * 2
    ys_model = [usl_predict(lam, sigma, kappa, 1 + (n_plot - 1) * c / (width - 1))
                for c in range(width)]
    y_max = max(max(ys_model), max(x for _, x in points)) * 1.1
    grid = [[" "] * width for _ in range(height)]

    def row(y: float) -> int:
        return max(0, min(height - 1, int((y_max - y) / y_max * (height - 1))))

    def col(n: float) -> int:
        return max(0, min(width - 1, int((n - 1) / (n_plot - 1) * (width - 1))))

    for c, y in enumerate(ys_model):
        grid[row(y)][c] = "."
    for n, x in points:
        grid[row(x)][col(n)] = "*"

    lines = ["   throughput"]
    for r, rowchars in enumerate(grid):
        y = y_max - (y_max / (height - 1)) * r
        lines.append(f"{y:>11.4g} |" + "".join(rowchars))
    lines.append(" " * 12 + "+" + "-" * width)
    lines.append(" " * 13 + "1" + " " * (width - 10) + f"{n_plot:>.0f}   concurrency N")
    lines.append(" " * 13 + "legend: '*' measured   '.' USL model (extrapolated past your data)")
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("points", help="CSV of N,throughput per line, or - for stdin")
    ap.add_argument("--latency", action="store_true",
                    help="second column is latency/time, not throughput (inverted internally)")
    ap.add_argument("--target", type=float, default=0.0,
                    help="a concurrency to predict throughput for")
    args = ap.parse_args()

    pts = read_points(args.points, args.latency)
    if len({n for n, _ in pts}) < 3:
        print("error: need at least 3 points with different N to fit a model", file=sys.stderr)
        return 1

    base_n, base_x = pts[0]
    per_worker_base = base_x / base_n
    speedups = [(n, x / base_x) for n, x in pts]

    print("\n=== Measured ===")
    if base_n != 1:
        print(f"  note: no N=1 point; speedup and efficiency are relative to N={base_n:g}.")
    print(f"  {'N':>8} {'throughput':>14} {'speedup':>9} {'efficiency':>11}")
    for n, x in pts:
        sp = x / base_x
        eff = (x / n) / per_worker_base
        print(f"  {n:>8.0f} {x:>14,.4g} {sp:>9.2f} {eff * 100:>10.1f}%")

    s_amdahl, e_amdahl = fit_amdahl(speedups, base_n)
    s_gust, e_gust = fit_gustafson(speedups, base_n)
    lam, sigma, kappa, e_usl = fit_usl(pts)
    if sigma != sigma or kappa != kappa:  # NaN: the USL regression had too little to work with
        print("error: could not fit the USL; supply at least two points with different N > 1",
              file=sys.stderr)
        return 1

    print("\n=== Amdahl (strong scaling) ===")
    print(f"  serial fraction s    {s_amdahl:.5f}  ({s_amdahl * 100:.3f}%)")
    print(f"  maximum speedup      {1 / s_amdahl:,.1f}x over one worker (as N → infinity)")
    for n in (2, 4, 8, 16, 32, 64, 128, 256):
        print(f"     N={n:<5} predicted speedup over one worker {amdahl(s_amdahl, n):>7.2f}x")
    print(f"  fit RMSE             {e_amdahl:.4f}")

    print("\n=== Gustafson (weak scaling) ===")
    print(f"  serial fraction s    {s_gust:.5f}")
    print(f"  fit RMSE             {e_gust:.4f}")
    if s_gust >= 0.999 or e_gust > 3 * max(e_amdahl, 1e-9):
        print("  DEGENERATE FIT: the data does not look like weak scaling (the speedup is")
        print("  sublinear, not linear in N). Ignore this section unless you actually grew the")
        print("  problem size with N.")
    print("  Note: Gustafson only applies if the problem size grows with N. If you measured a")
    print("  fixed problem, this fit is descriptive, not predictive.")

    print("\n=== Universal Scalability Law ===")
    print(f"  lambda (N=1 rate)    {lam:,.4g}")
    print(f"  sigma  (contention)  {sigma:.6f}")
    print(f"  kappa  (coherency)   {kappa:.8f}")
    print(f"  fit RMSE             {e_usl:.4g}")

    if kappa > 0:
        n_star = math.sqrt((1 - sigma) / kappa) if sigma < 1 else float("nan")
        if n_star == n_star and n_star > 0:
            peak = usl_predict(lam, sigma, kappa, n_star)
            print(f"\n  PEAK CONCURRENCY N* = {n_star:,.1f}  (throughput {peak:,.4g})")
            print(f"  Beyond N*, adding workers REDUCES throughput. Provisioning past this point")
            print(f"  costs money and makes the system slower.")
            if n_star < max(n for n, _ in pts):
                print("  Your measurements already include the retrograde region.")
    else:
        print("\n  kappa ≈ 0: no coherency penalty detected. Scaling is contention-limited only;")
        print(f"  the ceiling is ~1/sigma = {1 / sigma:,.1f}x if sigma > 0." if sigma > 0 else
              "  Near-linear scaling in the measured range.")

    if args.target:
        print(f"\n  Prediction at N={args.target:g}:")
        print(f"    USL      {usl_predict(lam, sigma, kappa, args.target):,.4g}")
        print(f"    Amdahl   "
              f"{base_x * amdahl(s_amdahl, args.target) / amdahl(s_amdahl, base_n):,.4g}")

    print()
    print(plot(pts, lam, sigma, kappa))

    print("\n  Interpretation guide:")
    print("   sigma large  → serialization: a lock, a shared queue, a single coordinator, or an")
    print("                  I/O path everyone funnels through. Find it with off-CPU profiling.")
    print("   kappa large  → crosstalk: cache-line ping-pong, all-to-all communication, or a")
    print("                  consistency protocol whose cost grows with participants.")
    print("   Extrapolation beyond ~2x your largest measured N is a hypothesis, not a forecast.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
