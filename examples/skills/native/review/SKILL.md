---
name: brainiac-review
description: Review native changes against specification, project constraints and current evidence.
---

Review the exact candidate, original specification, plan coverage, diff and check evidence. Confirm scope, existing language/toolchain and public contracts are preserved. Separate observed defects from questions and unsupported conclusions. Give each finding a concrete location, failure scenario, severity and needed correction or evidence.

Trace parser boundary arithmetic and error paths independently of the implementation's explanation. Check whether tests would detect overflow and a caller maximum smaller than a digit. For C++, inspect lifetime/invalidation and undefined operations; for Rust, inspect panic/error paths and any unsafe assumptions. Broader concurrency/performance audits apply only when the change introduces those mechanisms or makes those claims.

Check result identity and status: missing, stale, failed, cancelled or unsupported mandatory evidence blocks acceptance. Passing configured tests does not prove test adequacy. Distinguish source inspection, real executed tests and scripted reasoning fixtures in the report. A clean control may have no findings; do not invent defects to satisfy a quota.

Return review observations through the supported host contract. A reviewer role, selected skill or model-generated approval word is not an authenticated approval identity. Do not weaken mandatory checks or authorize effects. Independent review execution and approval admission remain responsibilities of the review system.
