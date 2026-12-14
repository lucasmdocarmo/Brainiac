# Third-party notices

**Who this is for:** anyone who redistributes Brainiac or wants to know where its content came from.

Brainiac's engine (`src/`) is original work; its dependencies are the crates listed in `Cargo.lock`,
each under its own licence. Brainiac's kit (`kit/`) includes content adapted from the two projects
below, both MIT-licensed. The MIT licence requires their notices to travel with the content:
dotnet-claude-kit's is reproduced at the end of this file, and ECC's is in
`kit/.claude/skills/cpp-coding-standards/NOTICE.md`.

## Adapted content

| Source | What came from it |
| --- | --- |
| [codewithmukesh/dotnet-claude-kit](https://github.com/codewithmukesh/dotnet-claude-kit) (by way of braniac-dotnet) | `kit/.claude/hooks/pre-bash-guard.sh` (the command parser and the git, `rm` and process rules; the build-tool rules are new), `kit/.claude/knowledge/decisions/007-command-word-guard.md` and `template.md`, and the DO/DON'T format and parts of the text of `rules/git-workflow.md`, `rules/hooks.md` and `rules/agents.md` |
| [ECC, "Everything Claude Code"](https://github.com/affaan-m/ECC) (MIT, Copyright (c) 2026 Affaan Mustafa), supplied by the maintainer | the outline of the `cpp-coding-standards` skill; text and examples rewritten and verified (see `kit/.claude/skills/cpp-coding-standards/NOTICE.md`, which reproduces the licence) |

`braniac-dotnet` is the name of a separate project; it is spelled that way on purpose.

Everything else in this repository is Brainiac's own work.

## Consulted, not reproduced

These sources were read as topic checklists while the skills were written. No text, table or code
from them is in the kit, so no notice is required. They are listed for transparency, and each
skill's `NOTICE.md` names the ones it used and how they were read.

| Source | Licence | Used for |
| --- | --- | --- |
| [low-level-dev-skills](https://github.com/mohitmishra786/low-level-dev-skills) (Copyright (c) 2026 chessMan), supplied by the maintainer | MIT | Topic checklist for the C++ systems skills (allocators, async I/O, binaries, build systems, compilers, computer architecture, debuggers, embedded, GPU, HPC, kernel, observability, profilers, QEMU, runtimes, security, virtualization, Zig). Errors found in it are recorded in the review logs in `docs/reviews/` |
| [low-level-dev-skills](https://github.com/mohitmishra786/low-level-dev-skills) (Copyright (c) 2026 chessMan), supplied by the maintainer | MIT | Topic checklist and commands to verify for the Rust skills `rust-memory-allocators`, `rust-lock-free-concurrency`, `rust-async-io-networking`, `rust-compiler-codegen-build`, `rust-debugging-profiling-observability`, `rust-unsafe-ffi-security` and `rust-embedded-os-systems`. Errors found in it are recorded in the review logs in `docs/reviews/` |
| The maintainer's C++ book collection | Copyrighted; not redistributed | Topics, pitfalls and the order of ideas. Errors found in the books are recorded in the review logs |
| The maintainer's Rust book collection | Copyrighted; not redistributed | Topics, pitfalls and the order of ideas. Errors found in the books are recorded in the review logs |
| Five Rust guide files supplied by the maintainer (`async.md`, `error-handling.md`, `ownership.md`, `testing.md`, `traits.md`) | None stated; origin not established | The list of topics of `rust-idioms` only (`kit/.claude/skills/rust-idioms/NOTICE.md`) |

The review logs are in `docs/reviews/cpp/` and `docs/reviews/rust/`.

---

## codewithmukesh/dotnet-claude-kit

MIT License

Copyright (c) 2025 Mukesh Murugan

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

---
