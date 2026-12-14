# Review Report Format

The deliverable is a written report, not a stream of findings dumped in arrival order. Assemble
it in this structure; `assets/review-report-template.md` is the same structure as a blank file
ready to fill in.

## 1. Scope & method

One paragraph. State what was reviewed (paths, modules), the target standard and toolchain
confirmed in the scope step, and — explicitly — what was *not* reviewed (vendored `third_party/`
code, build files, generated code) so the report's coverage claim is honest rather than implied.
Name the paths that were reviewed as latency-critical and the evidence that makes them so (a
stated budget, a benchmark, an annotation, the user's answer), or state that the repo declares none.

## 2. Executive summary

Three to six sentences. The overall health of the codebase, the two or three findings that matter
most regardless of what else is in the report, and one honest sentence about what is already
good. Write it to stand on its own: a reader who stops here must still have the main points.

## 3. Findings by severity

A count table first:

| Severity | Count |
|---|---|
| Blocker | |
| Major | |
| Minor | |
| Nit | |
| Praise | |

Then one subsection per severity, each finding in the exact format defined in `SKILL.md`'s
"Finding format" section — location, mechanism, why it matters here, fix, effort. Order findings
within a severity by how much of the codebase they touch, most pervasive first.

A hot-path finding (`hot-path-review.md`) also carries a `Confirm` line: the test or command whose
output would prove the cost. A cost that has not been measured is written as a hypothesis ("this
allocates on each call with libstdc++; confirm with ..."), never as a measured slowdown; a number
is quoted only with how, where and on what input it was taken, as percentiles rather than a mean.

## 4. Modernization opportunities

A table, not prose, matching the worked example in `modernization-and-library-guide.md`:

| Current pattern | Recommended replacement | Effort | Payoff |
|---|---|---|---|
| | | | |

Keep objective upgrades (RAII, smart pointers, `span`, `concepts`) and deliberate-choice
suggestions (which formatting library, whether to adopt Abseil) visibly separate — the former are
findings, the latter are options.

## 5. Architecture notes

Narrative, using `architecture-review-patterns.md`'s vocabulary (dependency direction, layering,
cohesion, extension points). If the review surface supports diagrams and a dependency or layering
picture would clarify more than prose, produce one — otherwise a clearly structured paragraph per
module relationship is sufficient; do not force a diagram where a sentence already carries the
point.

## 6. Quick wins vs. strategic work

Two lists, each item linked back to a specific finding above:

- **Quick wins** — fixable in an afternoon or less, high signal relative to effort (most Minor
  findings, some Major ones with a mechanical fix).
- **Strategic work** — a redesign, a dependency inversion, a build-architecture change; multi-sprint
  by nature. Say so plainly rather than understating the cost to make the report feel more
  actionable than it is.

## 7. What's already good

Required, not optional. Explicit Praise findings, each with the same evidence-and-mechanism
standard as a defect ("the error-handling policy in the `net/` module is applied consistently
across all twelve call sites, including the async ones — this is the pattern the rest of the
codebase should converge toward"). This section is what makes the rest of the report trusted
signal instead of a one-sided audit.

## Tone

Evidence-based and specific throughout. No finding without a location and a mechanism; no
severity without a stated reason when it could plausibly be argued either way. Praise held to the
same standard as criticism is what makes both halves credible.
