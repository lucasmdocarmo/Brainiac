# M2 closeout and M3 admission

Accepted locally on 2026-11-07. All fourteen M2 tasks are verified. M0/M1 remain closed; the backlog has 33 verified tasks and 40 planned before M3 implementation starts.

The full make check passed: formatting, warnings-denied Clippy, locked offline all-target build, 8 unit tests, 105 integration tests, one compile-fail doctest and SQLite recovery/corruption checks. Six ignored child entrypoints are invoked by parent tests. The complete Rust/C++ plan-to-export fixture passed in the focused run and full suite. Source input fingerprint and failed-attempt dispositions are in [BRC-026/028](BRC-026-028.md).

| Exit criterion | Observed evidence |
|---|---|
| Structured specifications, dependency tasks and native skills | Existing specification/planning/skill tests pass with frozen constraints and immutable revisions |
| Real C++ and Rust failure/repair | Compiling twenty-digit boundary defect fails real tests; scripted repair passes fresh native checks |
| Independent review and deterministic completion | Separate host-attested scripted review, required mappings, current evidence and task status govern completion |
| Delivery | Exported Git patch applies to another copy and reproduces corrected source; original targets and failed evidence remain unchanged |
| Interruption and recovery | Existing crash matrix, native cancellation, process-group shutdown, restart and unknown-effect guards pass |
| Negative controls | Stale/missing evidence, duplicate dispatch, unauthorized paths and unresolved findings cannot verify work |

M3-W01 BRC-029 is admitted. This is an offline host-driven controller with scripted reasoning. It does not establish live GPT/Claude capability, semantic test adequacy, model/reviewer quality, measured performance, hostile-code confinement, other-platform qualification or deployment. Export is a local immutable artifact, not a merge or publication. Arbitrary analysis and unsupported mandatory validators remain blocking.
