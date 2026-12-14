#!/usr/bin/env bash
# SessionStart (startup, compact): put the Brainiac essentials in front of the model.
#   compact   always: compaction summarises the conversation, and the rules must not be among
#             the things that get summarised away.
#   startup   only when the kit is loaded as a plugin. A copied kit's rules load by themselves
#             from .claude/rules; a plugin cannot ship rules, so this hook states them and says
#             where the kit's files are.
# The language notes follow the repo: C++, Rust, or both (also both when the repo is neither).
# Reads no git state: git needs the user's authorization, and this hook runs unasked.

source "$(dirname "$0")/lib/kit-mode.sh"
stands_down "$0" && exit 0

source "$(dirname "$0")/lib/hook-input.sh"
source "$(dirname "$0")/lib/repo-lang.sh"

HOOK_INPUT=""
[[ -t 0 ]] || HOOK_INPUT=$(cat)
SOURCE=$(hook_top_field "$HOOK_INPUT" source)
[[ -z "$SOURCE" ]] && SOURCE=compact
MODE=$(kit_mode "$0")
[[ $SOURCE != compact && $MODE == copied ]] && exit 0

DIR="${CLAUDE_PROJECT_DIR:-.}"
LANGS=$(repo_langs "$DIR")
[[ -z "$LANGS" ]] && LANGS=$'cpp\nrust'

if [[ $SOURCE == compact ]]; then
  TEXT="=== BRAINIAC CONTEXT RESTORED AFTER COMPACTION ==="
else
  TEXT="=== BRAINIAC ==="
fi
TEXT="$TEXT
Repo: $(basename "$DIR") · Brainiac"

if [[ $MODE == plugin ]]; then
  ROOT=$(kit_root "$0")
  TEXT="$TEXT
Brainiac kit files: $ROOT. A path written as .claude/<x> in a Brainiac file is $ROOT/<x>.
The kit is loaded as a plugin, so its rules are not loaded for you: read $ROOT/brainiac/BRAINIAC.md before the first change, and the rules in $ROOT/rules for the language you work in."
fi

TEXT="$TEXT

SAFETY (full text: .claude/brainiac/BRAINIAC.md)
- No git command of any kind without the user's explicit authorization for that action.
- No Claude API or Console billing: no API keys, no 'claude -p', no calls to api.anthropic.com. Never run 'brainiac provider live' or 'brainiac provider smoke': the operator runs those.
- Nothing leaves the repo and nothing on the machine changes without the user: no publishing or uploading, no installs outside the repo, no deleting a cache other projects share.
- Small steps; tests for new behaviour; the repo's own conventions, toolchain and build system win.
- Confirm a fact (compile it with the repo's toolchain, read the reference, check the skill) before stating it."

case "$LANGS" in *cpp*)
  TEXT="$TEXT

C++ (full text: .claude/brainiac/cpp.md)
- Never install outside the repo (cmake --install needs --prefix; no 'make install', no sudo), never empty a shared cache (Conan, vcpkg, ccache), never 'conan upload'.
- RAII and explicit ownership: no new/delete in application code; raw pointers and views never own and never outlive their target. No undefined behaviour.
- One error strategy (the repo's); no ignored failure, no empty catch, no exception out of a destructor.
- No secrets in source, CMake files, presets, tests or logs; no unbounded C string functions; input is never a format string.
- The language standard and the dependencies are the repo's: pinned, never raised or vendored as a side effect. C++26 is still a draft.
- VERIFY: configure + build with warnings as errors · ctest --output-on-failure --no-tests=error · clang-format --dry-run --Werror · clang-tidy -p <build-dir> · sanitizers for memory, lifetime or thread changes"
  ;;
esac

case "$LANGS" in *rust*)
  TEXT="$TEXT

RUST (full text: .claude/brainiac/rust.md)
- Never 'cargo publish', 'yank', 'owner', 'login'; never delete ~/.cargo or ~/.rustup; never read a registry token.
- No installs or removals outside the repo ('cargo install'/'uninstall', rustup toolchains, components, targets): the user's call. Run nightly commands with RUSTUP_AUTO_INSTALL=0.
- Safe Rust first. Every unsafe block is minimal, has a // SAFETY: comment, sits behind a safe API and is tested under Miri.
- Expected failures return Result and propagate with ?. No unwrap/expect/panic on a path input can reach.
- No secrets in source, Cargo.toml, tests or logs; no secrets in Debug output.
- Cargo.lock is Cargo's: never hand-edit; no 'cargo update' as a side effect. Toolchain = rust-toolchain.toml / rust-version.
- VERIFY: cargo fmt --all -- --check · cargo clippy --workspace --all-targets --all-features (warnings denied) · cargo test --workspace --all-features (a run of 0 tests checked nothing)"
  ;;
esac

TEXT="$TEXT

PROGRESS: after a task that changed files in the repo, append one line to .claude/progress.log; read-only work adds no line.
=== END ==="

printf '{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":%s}}\n' "$(json_string "$TEXT")"
exit 0
