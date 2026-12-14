#!/usr/bin/env bash
# Tests eng/install-kit.sh against throwaway repositories. Prints one line per failed case and a
# summary; exits 1 when a case fails.
#   bash eng/test-install.sh
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
installer="$repo/eng/install-kit.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/brainiac-install-test.XXXXXX") || exit 1
trap 'rm -rf "$work"' EXIT
pass=0
fail=0
ok() { pass=$((pass + 1)); }
no() { fail=$((fail + 1)); printf '   x   %s\n' "$1"; }
check() { if eval "$2" 2>/dev/null; then ok; else no "$1"; fi; } # <name> <condition>
run() { bash "$installer" "$@" >"$work/out" 2>"$work/err"; } # sets $?
fresh() { rm -rf "$work/$1" && mkdir -p "$work/$1" && printf '%s' "$work/$1"; }

# --- C++ only ------------------------------------------------------------------------------------
p=$(fresh cpp)
run --project "$p" --lang cpp
check "cpp: exits 0" '[[ $? -eq 0 ]]'
check "cpp: core rule installed" '[[ -f $p/.claude/rules/00-brainiac.md ]]'
check "cpp: cpp rules installed" '[[ -f $p/.claude/rules/cpp/hot-path.md ]]'
check "cpp: no rust rules" '[[ ! -e $p/.claude/rules/rust ]]'
check "cpp: cpp skill installed" '[[ -f $p/.claude/skills/cpp-stl/SKILL.md ]]'
check "cpp: no rust skill" '[[ ! -e $p/.claude/skills/rust-idioms ]]'
check "cpp: no rust command" '[[ ! -e $p/.claude/commands/rust-review.md ]]'
check "cpp: no rust agent" '[[ ! -e $p/.claude/agents/rust-debugger.md ]]'
check "cpp: no rust foundation" '[[ ! -e $p/.claude/brainiac/rust.md && -f $p/.claude/brainiac/cpp.md ]]'
check "cpp: hooks installed" '[[ -f $p/.claude/hooks/pre-bash-guard.sh && -f $p/.claude/hooks/lib/repo-lang.sh ]]'
check "cpp: settings installed" '[[ -f $p/.claude/settings.json ]]'
check "cpp: plugin files not copied" '[[ ! -e $p/.claude/.claude-plugin && ! -e $p/.claude/hooks/hooks.json ]]'
check "cpp: lock names the language" 'grep -q "\"languages\": \[\"cpp\"\]" $p/.claude/brainiac/kit.lock.json'
check "cpp: lock names the version" 'grep -q "\"version\": \"[0-9]" $p/.claude/brainiac/kit.lock.json'
check "cpp: AGENTS.md created with one section" '[[ $(grep -c "brainiac:begin" $p/AGENTS.md) -eq 1 && $(grep -c "brainiac:end" $p/AGENTS.md) -eq 1 ]]'
check "cpp: AGENTS.md names the repo" 'grep -q "\*\*cpp\*\*" $p/AGENTS.md'
check "cpp: AGENTS.md verify text is C++" 'grep -q "ctest" $p/AGENTS.md && ! grep -q "cargo clippy" $p/AGENTS.md'
check "cpp: CLAUDE.md created" 'grep -q "@.claude/brainiac/cpp.md" $p/CLAUDE.md && ! grep -q "rust.md" $p/CLAUDE.md'
check "cpp: no placeholder left" '! grep -rq "{{" $p/AGENTS.md $p/CLAUDE.md'
check "cpp: pointer files" '[[ -f $p/.github/copilot-instructions.md && -f $p/.cursor/rules/brainiac.mdc ]]'
check "cpp: templates not copied" '[[ ! -e $p/templates && ! -e $p/.claude/templates ]]'
# the installed guard uses the lock: this repo has no root marker at all, the lock says C++
check "cpp: installed guard allows rm -rf build" 'printf "%s" "{\"tool_input\":{\"command\":\"rm -rf build\"}}" | CLAUDE_PROJECT_DIR=$p bash $p/.claude/hooks/pre-bash-guard.sh >/dev/null 2>&1'
check "cpp: installed guard blocks rm -rf target" '! printf "%s" "{\"tool_input\":{\"command\":\"rm -rf target\"}}" | CLAUDE_PROJECT_DIR=$p bash $p/.claude/hooks/pre-bash-guard.sh >/dev/null 2>&1'

# --- Rust only -----------------------------------------------------------------------------------
p=$(fresh rust)
run --project "$p" --lang rust
check "rust: exits 0" '[[ $? -eq 0 ]]'
check "rust: rust rules, no cpp rules" '[[ -f $p/.claude/rules/rust/hot-path.md && ! -e $p/.claude/rules/cpp ]]'
check "rust: rust skill, no cpp skill" '[[ -f $p/.claude/skills/rust-idioms/SKILL.md && ! -e $p/.claude/skills/cpp-stl ]]'
check "rust: advanced-rust-engineering is a rust skill" '[[ -f $p/.claude/skills/advanced-rust-engineering/SKILL.md ]]'
check "rust: crate-edition helper installed" '[[ -f $p/.claude/hooks/lib/crate-edition.sh ]]'
check "rust: lock" 'grep -q "\"languages\": \[\"rust\"\]" $p/.claude/brainiac/kit.lock.json'
check "rust: verify text is Rust" 'grep -q "cargo clippy" $p/AGENTS.md && ! grep -q "ctest" $p/AGENTS.md'

# --- both ----------------------------------------------------------------------------------------
p=$(fresh both)
run --project "$p" --lang both
check "both: exits 0" '[[ $? -eq 0 ]]'
check "both: both rule sets" '[[ -f $p/.claude/rules/rust/testing.md && -f $p/.claude/rules/cpp/testing.md ]]'
check "both: lock" 'grep -q "\"languages\": \[\"cpp\", \"rust\"\]" $p/.claude/brainiac/kit.lock.json'
check "both: CLAUDE.md imports both" 'grep -q "@.claude/brainiac/cpp.md" $p/CLAUDE.md && grep -q "@.claude/brainiac/rust.md" $p/CLAUDE.md'
check "both: every kit file under .claude is there" '[[ $(cd $p/.claude && find . -type f | wc -l) -eq $(($(grep -c "\"path\": \"\.claude/" $repo/kit/manifest.json) - 2 + 1)) ]]'

# --- running it again changes nothing ------------------------------------------------------------
before=$(cd "$p" && find . -type f -exec cksum {} + | LC_ALL=C sort | cksum)
run --project "$p" --lang both
check "again: exits 0" '[[ $? -eq 0 ]]'
after=$(cd "$p" && find . -type f -exec cksum {} + | LC_ALL=C sort | cksum)
check "again: no file changed" '[[ "$before" == "$after" ]]'
check "again: says nothing was copied" 'grep -q "0 copied" $work/out'
check "again: still one section" '[[ $(grep -c "brainiac:begin" $p/AGENTS.md) -eq 1 ]]'

# --- a repo that already has files ---------------------------------------------------------------
p=$(fresh existing)
mkdir -p "$p/.claude/rules" "$p/.claude"
printf 'mine\n' >"$p/.claude/rules/00-brainiac.md"
printf '{ "mine": true }\n' >"$p/.claude/settings.json"
printf '# My project\n\nMy own rules.\n' >"$p/AGENTS.md"
printf '# My CLAUDE\n' >"$p/CLAUDE.md"
run --project "$p" --lang rust
check "existing: exits 0" '[[ $? -eq 0 ]]'
check "existing: a changed rule is kept" '[[ $(cat $p/.claude/rules/00-brainiac.md) == mine ]]'
check "existing: settings.json is kept" 'grep -q mine $p/.claude/settings.json'
check "existing: the kept files are reported" 'grep -q "kept.*\.claude/settings.json" $work/out && grep -q "kept.*00-brainiac.md" $work/out'
check "existing: says how to finish settings by hand" 'grep -qi "merge" $work/out'
check "existing: AGENTS.md keeps its text and gains the section" 'grep -q "My own rules" $p/AGENTS.md && [[ $(grep -c "brainiac:begin" $p/AGENTS.md) -eq 1 ]]'
check "existing: CLAUDE.md is kept" '[[ $(cat $p/CLAUDE.md) == "# My CLAUDE" ]]'
check "existing: says what to add to CLAUDE.md" 'grep -q "@.claude/brainiac/BRAINIAC.md" $work/out'
# a later run with another language replaces the section, not the text around it
run --project "$p" --lang both
check "existing: section replaced in place" 'grep -q "My own rules" $p/AGENTS.md && [[ $(grep -c "brainiac:begin" $p/AGENTS.md) -eq 1 ]] && grep -q "ctest" $p/AGENTS.md'
check "existing: lock updated" 'grep -q "\"languages\": \[\"cpp\", \"rust\"\]" $p/.claude/brainiac/kit.lock.json'

# --- dry run -------------------------------------------------------------------------------------
p=$(fresh dry)
run --project "$p" --lang cpp --dry-run
check "dry-run: exits 0" '[[ $? -eq 0 ]]'
check "dry-run: writes nothing" '[[ -z "$(ls -A $p)" ]]'
check "dry-run: says what it would do" 'grep -q "would copy" $work/out'

# --- refusals ------------------------------------------------------------------------------------
run --project "$work/does-not-exist" --lang cpp
check "refuses a missing project" '[[ $? -eq 2 ]] && grep -q "not a directory" $work/err'
p=$(fresh badlang)
run --project "$p" --lang go
check "refuses an unknown language" '[[ $? -eq 2 ]] && grep -q "cpp, rust or both" $work/err'
run --lang cpp
check "refuses a missing --project" '[[ $? -eq 2 ]]'
run --project "$repo" --lang both
check "refuses the Brainiac repository itself" '[[ $? -eq 2 ]] && grep -q "Brainiac repository" $work/err'
run --project "$p" --lang cpp --frobnicate
check "refuses an unknown option" '[[ $? -eq 2 ]]'
p=$(fresh "with space")
run --project "$p" --lang rust
check "a path with a space works" '[[ $? -eq 0 && -f "$p/.claude/rules/rust/testing.md" ]]'

if ((fail)); then
  printf '   install check: %d of %d cases FAILED\n' "$fail" "$((pass + fail))"
  exit 1
fi
printf '   install check: %d cases OK\n' "$pass"
