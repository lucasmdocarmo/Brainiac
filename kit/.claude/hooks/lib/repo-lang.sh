#!/usr/bin/env bash
# Shared helper: which of the kit's languages a repo uses. The guards use it to decide what is
# build output (and may be deleted); the session context uses it to pick the language notes.
#
#   source "$(dirname "$0")/lib/repo-lang.sh"
#   repo_langs [dir]        prints "cpp", "rust", both (one per line, cpp first) or nothing
#
# dir defaults to $CLAUDE_PROJECT_DIR, then to the current directory. The answer comes from:
#   1. the kit's lock file, <dir>/.claude/brainiac/kit.lock.json, when it lists "languages":
#      it records what the user chose when the kit was installed;
#   2. otherwise the files at the root of the repo: CMakeLists.txt, CMakePresets.json,
#      meson.build, conanfile.txt, conanfile.py or vcpkg.json mean C++; Cargo.toml means Rust.
# Only the root is looked at: a crate in a subdirectory of an otherwise unmarked repo is not
# detected, and the guards then allow nothing extra. That is the safe direction.

repo_langs() {
  local dir=${1:-${CLAUDE_PROJECT_DIR:-.}} lock listed="" cpp=0 rust=0 f
  lock="$dir/.claude/brainiac/kit.lock.json"
  if [[ -f "$lock" ]]; then
    listed=$(tr -d '\n' <"$lock" 2>/dev/null | sed -n 's/.*"languages"[[:space:]]*:[[:space:]]*\[\([^]]*\)\].*/\1/p')
    case "$listed" in *'"cpp"'*) cpp=1 ;; esac
    case "$listed" in *'"rust"'*) rust=1 ;; esac
  fi
  if ((cpp == 0 && rust == 0)); then
    for f in CMakeLists.txt CMakePresets.json meson.build conanfile.txt conanfile.py vcpkg.json; do
      [[ -e "$dir/$f" ]] && cpp=1
    done
    [[ -e "$dir/Cargo.toml" ]] && rust=1
  fi
  ((cpp)) && echo cpp
  ((rust)) && echo rust
  return 0
}
