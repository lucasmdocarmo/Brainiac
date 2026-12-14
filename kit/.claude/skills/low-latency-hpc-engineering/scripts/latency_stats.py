#!/usr/bin/env python3
"""Latency distribution statistics with the corrections that make them honest.

Standard library only. Reads one numeric sample per line (blank lines and lines starting
with '#' ignored), from a file or stdin.

  Single distribution:
      python3 latency_stats.py samples.txt --unit us
      cat samples.txt | python3 latency_stats.py - --unit ns

  Coordinated-omission correction (closed-loop harness at a fixed interval):
      python3 latency_stats.py samples.txt --correct-co --interval 100 --unit us

  A/B comparison (before vs after), with a rank test and a bootstrap CI of the difference:
      python3 latency_stats.py before.txt --compare after.txt --unit us

Why each option exists:
  --correct-co  A closed-loop load generator stalls when the system stalls, so the pause is
                recorded as one slow sample instead of the many requests that should have been
                sent during it. The correction re-inserts the missing samples, with the same
                rule as HdrHistogram's recordValueWithExpectedInterval. It is an estimate: an
                open-loop measurement is better. See
                references/benchmarking-and-statistics.md section 4.
  --compare     Latency samples are not normal, so this uses Mann-Whitney U (normal
                approximation) plus a bootstrap CI of the median difference, and reports the
                size of the difference, because with large N everything is "significant".

Limits to keep in mind: the rank test and the bootstrap both assume independent samples.
Latencies from one run are usually autocorrelated, and coordinated-omission-corrected samples
are derived from each other, so the intervals and p-values are then too optimistic. Compare
across several process invocations before believing a small difference.

The script only reads its input and prints; it writes no files.
"""

from __future__ import annotations

import argparse
import math
import random
import sys
from typing import List, Sequence, Tuple

PCTS = (50.0, 75.0, 90.0, 99.0, 99.9, 99.99)


# ----------------------------------------------------------------------------- input


def read_samples(path: str) -> List[float]:
    stream = sys.stdin if path == "-" else open(path, "r", encoding="utf-8")
    try:
        out: List[float] = []
        for lineno, raw in enumerate(stream, 1):
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            # tolerate CSV: take the first numeric field
            fields = line.replace(",", " ").split()
            try:
                value = float(fields[0])
            except (ValueError, IndexError):
                print(f"warning: line {lineno}: not a number: {line!r}", file=sys.stderr)
                continue
            if not math.isfinite(value):
                print(f"warning: line {lineno}: not a finite number: {line!r}", file=sys.stderr)
                continue
            out.append(value)
        nonpos = sum(1 for x in out if x <= 0)
        if nonpos:
            print(
                f"warning: {nonpos} sample(s) are <= 0. A latency cannot be. Usual causes: a "
                "timestamp subtraction that crossed a clock adjustment (use CLOCK_MONOTONIC or "
                "rdtsc, never CLOCK_REALTIME), an unsigned wraparound, or a units mix-up. "
                "Percentiles are still computed, but the low tail is not trustworthy.",
                file=sys.stderr,
            )
        return out
    finally:
        if stream is not sys.stdin:
            stream.close()


# ------------------------------------------------------------------------ statistics


def percentile(sorted_xs: Sequence[float], p: float) -> float:
    """Nearest-rank percentile: the value at or below which p% of samples fall.

    Nearest-rank is used rather than interpolation because latency percentiles should be an
    observed sample, not a value that never occurred.
    """
    if not sorted_xs:
        return float("nan")
    if p <= 0:
        return sorted_xs[0]
    if p >= 100:
        return sorted_xs[-1]
    rank = math.ceil(p / 100.0 * len(sorted_xs))
    return sorted_xs[min(max(rank, 1), len(sorted_xs)) - 1]


def mean(xs: Sequence[float]) -> float:
    return sum(xs) / len(xs) if xs else float("nan")


def stddev(xs: Sequence[float]) -> float:
    if len(xs) < 2:
        return 0.0
    m = mean(xs)
    return math.sqrt(sum((x - m) ** 2 for x in xs) / (len(xs) - 1))


def correct_coordinated_omission(xs: Sequence[float], interval: float) -> List[float]:
    """Re-insert the samples a closed-loop harness failed to send during a stall.

    For a sample of duration t recorded when the intended send interval was `interval`,
    the requests that should have been issued while it was outstanding were never sent;
    each would have observed the remaining stall. Add t-interval, t-2*interval, ... for as
    long as the value is still >= interval. This is the rule HdrHistogram applies in
    recordValueWithExpectedInterval (AbstractHistogram.recordSingleValueWithExpectedInterval).
    """
    if interval <= 0:
        raise ValueError("--interval must be > 0")
    out: List[float] = []
    capped = 0
    for t in xs:
        out.append(t)
        extra = t - interval
        # cap the synthetic expansion so a single pathological sample cannot dominate memory
        guard = 0
        while extra >= interval and guard < 1_000_000:
            out.append(extra)
            extra -= interval
            guard += 1
        if extra >= interval:
            capped += 1
    if capped:
        print(f"warning: {capped} sample(s) needed more than 1,000,000 synthetic samples each; "
              "the correction was cut there, so the corrected tail is understated. Check that "
              "--interval is in the same unit as the samples.", file=sys.stderr)
    return out


def bootstrap_ci(
    xs: Sequence[float],
    stat,
    iters: int = 5000,
    alpha: float = 0.05,
    seed: int = 12345,
) -> Tuple[float, float]:
    """Percentile bootstrap CI.

    It assumes nothing about the shape of the distribution, which suits latency data. It does
    assume the samples are independent and identically distributed; for autocorrelated samples
    the interval is too narrow. For an extreme quantile the interval is only meaningful when
    there are many samples beyond that quantile.
    """
    if len(xs) < 2:
        return (float("nan"), float("nan"))
    rng = random.Random(seed)
    n = len(xs)
    reps = []
    for _ in range(iters):
        sample = [xs[rng.randrange(n)] for _ in range(n)]
        reps.append(stat(sample))
    reps.sort()
    lo = reps[int((alpha / 2) * len(reps))]
    hi = reps[min(int((1 - alpha / 2) * len(reps)), len(reps) - 1)]
    return (lo, hi)


def median_of(xs: Sequence[float]) -> float:
    s = sorted(xs)
    return percentile(s, 50.0)


def mann_whitney_u(a: Sequence[float], b: Sequence[float]) -> Tuple[float, float]:
    """Mann-Whitney U with the normal approximation and tie correction.

    Returns (U, two-sided p). Valid for large samples, which is the case that matters here.
    """
    na, nb = len(a), len(b)
    if na == 0 or nb == 0:
        return (float("nan"), float("nan"))
    combined = [(v, 0) for v in a] + [(v, 1) for v in b]
    combined.sort(key=lambda t: t[0])

    # average ranks over ties
    ranks = [0.0] * len(combined)
    tie_term = 0.0
    i = 0
    while i < len(combined):
        j = i
        while j + 1 < len(combined) and combined[j + 1][0] == combined[i][0]:
            j += 1
        avg_rank = (i + j) / 2.0 + 1.0
        for k in range(i, j + 1):
            ranks[k] = avg_rank
        t = j - i + 1
        if t > 1:
            tie_term += t ** 3 - t
        i = j + 1

    rank_sum_a = sum(r for r, (_, grp) in zip(ranks, combined) if grp == 0)
    u_a = rank_sum_a - na * (na + 1) / 2.0
    u = min(u_a, na * nb - u_a)

    mu = na * nb / 2.0
    n = na + nb
    sigma_sq = (na * nb / 12.0) * ((n + 1) - tie_term / (n * (n - 1))) if n > 1 else 0.0
    if sigma_sq <= 0:
        return (u, float("nan"))
    z = (u - mu) / math.sqrt(sigma_sq)
    p = 2.0 * (1.0 - 0.5 * (1.0 + math.erf(abs(z) / math.sqrt(2.0))))
    return (u, max(0.0, min(1.0, p)))


# --------------------------------------------------------------------------- reporting


def fmt(v: float, unit: str) -> str:
    if v != v:  # NaN
        return "n/a"
    if abs(v) >= 1000:
        return f"{v:,.1f} {unit}"
    if abs(v) >= 1:
        return f"{v:.3f} {unit}"
    return f"{v:.5f} {unit}"


def histogram(sorted_xs: Sequence[float], unit: str, buckets: int = 12, width: int = 44) -> str:
    """Log-scale bucket histogram: latency spans orders of magnitude, so linear bins lie."""
    # Anchor the low edge at the 0.5th percentile, not the raw minimum. A single
    # near-zero or negative sample (clock glitch, bad parse, a subtraction that went
    # negative) would otherwise stretch the log range until every real observation
    # lands in the last bucket.
    p005 = sorted_xs[max(0, int(0.005 * len(sorted_xs)) - 1)]
    lo = max(p005, 1e-12)
    hi = max(sorted_xs)
    if lo >= hi:
        lo = max(hi / 1e3, 1e-12)
    if hi <= lo:
        return "  (all samples identical)"
    log_lo, log_hi = math.log10(lo), math.log10(hi)
    step = (log_hi - log_lo) / buckets
    counts = [0] * buckets
    for x in sorted_xs:
        idx = int((math.log10(max(x, lo)) - log_lo) / step) if step > 0 else 0
        counts[min(idx, buckets - 1)] += 1
    peak = max(counts) or 1
    lines = []
    for i, c in enumerate(counts):
        edge_lo = 10 ** (log_lo + i * step)
        bar = "#" * int(width * c / peak)
        pct = 100.0 * c / len(sorted_xs)
        lines.append(f"  >={edge_lo:12.4g} {unit:<3} |{bar:<{width}}| {c:>9,} ({pct:5.2f}%)")
    return "\n".join(lines)


def describe(xs: Sequence[float], unit: str, label: str, boot: int) -> None:
    s = sorted(xs)
    n = len(s)
    m, sd = mean(s), stddev(s)
    cv2 = (sd / m) ** 2 if m > 0 else float("nan")

    print(f"\n=== {label} ===")
    print(f"  samples            {n:,}")
    print(f"  min                {fmt(s[0], unit)}")
    for p in PCTS:
        if n < 100 and p > 99.0:
            continue  # a p99.9 from <100 samples is the max, and reporting it is dishonest
        print(f"  p{p:<17g} {fmt(percentile(s, p), unit)}")
    print(f"  max                {fmt(s[-1], unit)}")
    print(f"  mean               {fmt(m, unit)}")
    print(f"  stddev             {fmt(sd, unit)}")
    if cv2 != cv2:  # NaN: mean is not positive
        print("  CV^2 (variability) n/a   (mean is not positive)")
    else:
        print(f"  CV^2 (variability) {cv2:.3f}   "
              f"{'(below 1: less variable than an exponential distribution)' if cv2 < 1 else '(1 or more: service-time spread inflates queueing delay)'}")
    if percentile(s, 50) > 0:
        print(f"  p99/p50 ratio      {percentile(s, 99) / percentile(s, 50):.2f}")

    if boot > 0 and n >= 20:
        lo, hi = bootstrap_ci(s, median_of, iters=boot)
        print(f"  median 95% CI      [{fmt(lo, unit)}, {fmt(hi, unit)}]")
        if n >= 1000:
            # with fewer samples there are too few observations beyond p99 for a usable interval
            lo99, hi99 = bootstrap_ci(s, lambda v: percentile(sorted(v), 99.0), iters=boot)
            print(f"  p99    95% CI      [{fmt(lo99, unit)}, {fmt(hi99, unit)}]")

    print("\n  distribution (log-scale buckets)")
    print(histogram(s, unit))

    if cv2 > 2.0:
        print("\n  NOTE: CV^2 > 2 means service-time variability, not utilization, is likely")
        print("        driving the tail. Splitting heterogeneous work into separate queues")
        print("        usually beats making the median faster. See latency-budgets-and-tails.md.")


def compare(a: Sequence[float], b: Sequence[float], unit: str, boot: int) -> None:
    sa, sb = sorted(a), sorted(b)
    print("\n=== A/B comparison ===")
    print(f"  {'metric':<12} {'A (baseline)':>16} {'B (candidate)':>16} {'delta':>12}")
    for name, p in (("p50", 50.0), ("p90", 90.0), ("p99", 99.0), ("p99.9", 99.9)):
        if (len(sa) < 100 or len(sb) < 100) and p > 99.0:
            continue
        va, vb = percentile(sa, p), percentile(sb, p)
        d = (vb - va) / va * 100 if va else float("nan")
        print(f"  {name:<12} {fmt(va, unit):>16} {fmt(vb, unit):>16} {d:>11.1f}%")
    ma, mb = mean(sa), mean(sb)
    print(f"  {'mean':<12} {fmt(ma, unit):>16} {fmt(mb, unit):>16} "
          f"{((mb - ma) / ma * 100 if ma else float('nan')):>11.1f}%")

    u, p = mann_whitney_u(sa, sb)
    diff = median_of(sb) - median_of(sa)
    print(f"\n  Mann-Whitney U     U={u:,.0f}  p={p:.2e}"
          f"   {'(distributions differ)' if p < 0.05 else '(no evidence of a difference)'}")

    if boot > 0:
        rng = random.Random(999)
        reps = []
        for _ in range(boot):
            ra = [sa[rng.randrange(len(sa))] for _ in range(len(sa))]
            rb = [sb[rng.randrange(len(sb))] for _ in range(len(sb))]
            reps.append(median_of(rb) - median_of(ra))
        reps.sort()
        lo = reps[int(0.025 * len(reps))]
        hi = reps[min(int(0.975 * len(reps)), len(reps) - 1)]
        print(f"  median difference  {fmt(diff, unit)}  95% CI [{fmt(lo, unit)}, {fmt(hi, unit)}]")
        if lo <= 0 <= hi:
            print("  VERDICT: the CI of the difference includes zero — not a demonstrated change.")
        else:
            print("  VERDICT: the CI excludes zero. Now ask whether the effect size is worth the cost,")
            print("           and whether it exceeds your measured run-to-run noise floor.")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("samples", help="file with one numeric sample per line, or - for stdin")
    ap.add_argument("--compare", metavar="FILE", help="second sample file for an A/B comparison")
    ap.add_argument("--unit", default="us", help="unit label for output (default: us)")
    ap.add_argument("--correct-co", action="store_true",
                    help="apply coordinated-omission correction (requires --interval)")
    ap.add_argument("--interval", type=float, default=0.0,
                    help="intended send interval, same unit as the samples")
    ap.add_argument("--bootstrap", type=int, default=2000,
                    help="bootstrap iterations for confidence intervals (0 disables; the cost is "
                         "iterations x N log N, so lower it or disable it for millions of samples)")
    args = ap.parse_args()

    xs = read_samples(args.samples)
    if not xs:
        print("error: no samples read", file=sys.stderr)
        return 1

    label = f"{args.samples}"
    if args.correct_co:
        if args.interval <= 0:
            print("error: --correct-co requires --interval > 0", file=sys.stderr)
            return 1
        before = len(xs)
        xs = correct_coordinated_omission(xs, args.interval)
        print(f"coordinated-omission correction: {before:,} -> {len(xs):,} samples "
              f"(interval {args.interval} {args.unit})")
        label += " (CO-corrected)"

    describe(xs, args.unit, label, args.bootstrap)

    if args.compare:
        ys = read_samples(args.compare)
        if not ys:
            print("error: no samples in --compare file", file=sys.stderr)
            return 1
        compare_label = f"{args.compare}"
        if args.correct_co:
            ys = correct_coordinated_omission(ys, args.interval)
            compare_label += " (CO-corrected)"
        describe(ys, args.unit, compare_label, args.bootstrap)
        compare(xs, ys, args.unit, args.bootstrap)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
