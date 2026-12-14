---
name: brainiac-cpp
description: Engineer C++ changes while preserving the target standard, ABI, ownership and build conventions.
---

Inspect captured CMake/preset/compiler declarations and existing interfaces before proposing code. Preserve the client's C++ standard, ABI, exception policy, dependency set and test framework. The fixture uses C++17; do not upgrade it because Brainiac has a newer new-project default.

Identify owning objects, borrowed ranges and invalidation points. Prefer existing RAII value types; introduce allocation, shared ownership or concurrency only when the requirement needs it. Make failure and lifetime contracts explicit at interfaces. Never treat absence of compiler errors as proof of defined behavior.

For unsigned decimal accumulation, establish the digit range first and prove the next multiply/add remains within the caller's bound before executing it. Include a maximum smaller than the next digit: subtracting that digit first would underflow. Check empty input and all bytes; avoid locale-dependent acceptance and signed-char classification pitfalls. Keep the existing public result/error representation.

Propose focused patches and criterion-linked tests through native contracts. Run the frozen compiler/build/test workflow through authorized tools, preserve configuration identities and report failures as failures. Record workload and measured evidence before any speed claim. These instructions cannot authorize installation, publication or deployment.
