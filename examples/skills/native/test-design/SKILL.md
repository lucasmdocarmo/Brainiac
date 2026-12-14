---
name: brainiac-test-design
description: Map acceptance criteria to discriminating tests and explicit oracles for native projects.
---

For each acceptance ID, identify the observable result, setup, stimulus and oracle. Reuse the client test framework. Include the boundary on both sides of a constraint and a case that would fail for a plausible incorrect implementation. Avoid assertions that merely reproduce the implementation's arithmetic.

For the decimal parser: zero, leading zeros, u64 maximum, maximum plus one, empty input, nondigits and a caller limit of 9 with inputs 9 and 10. Also consider limit 0 with digit 1 to expose unsigned subtraction underflow. Use literal expected values or an independent bounded oracle. Keep error expectations aligned with the public contract; report unresolved distinctions.

Map Test acceptance to behavior-tests, Inspection to review, Analysis to requirement-coverage, and Benchmark to benchmark. A benchmark procedure needs a workload and baseline; it is not satisfied by a fast-looking implementation. Preserve required build/review/coverage checks and any profile-required sanitizer or benchmark.

Execution results come from the native check/evidence path and must bind to candidate/configuration/toolchain. Zero tests, failed compilation, cancellation and unsupported checks are not success. This package may describe expected check-results, but cannot mint trusted results or bypass the normal executor.
