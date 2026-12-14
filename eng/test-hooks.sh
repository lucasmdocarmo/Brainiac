#!/usr/bin/env bash
# What the kit's hooks decide: what each must block, what it must let through, and what it says.
# Each case sends a hook the JSON payload Claude Code sends. No network, no Claude, no compiler.
#   bash eng/test-hooks.sh
#   ONLY=A,B bash eng/test-hooks.sh          run only the named sections
#   HOOKS=/path/to/hooks bash eng/test-hooks.sh   test another copy of the hooks
#
# Sections
#   K  lib/repo-lang.sh and lib/kit-mode.sh
#   A  bash guard: git, rm, processes (the same in every kind of repo)
#   B  bash guard: C++ tools            C  bash guard: Rust tools
#   D  bash guard: what a repo's language allows
#   E  billing guard                    F  file protection
#   N  A to F again with jq missing from PATH
#   G  format hooks                     H  test summary
#   I  session context                  J  two copies of the kit at once (plugin and project)
#   R  the real formatters accept the options the hooks pass (skipped when a tool is not installed)
#
# A "context" is a throwaway repo the hooks see as the project (CLAUDE_PROJECT_DIR):
#   cpp (CMakeLists.txt), rust (Cargo.toml), mixed (both), none (neither).
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
hooks=${HOOKS:-"$repo/kit/.claude/hooks"}
only=${ONLY:-}
failures=0
cases=0
skipped=0
skipped_tools=""
bash_bin=$(command -v bash)

fixtures=$(mktemp -d)
fixtures=$(cd "$fixtures" && pwd -P)
trap 'rm -rf "$fixtures"' EXIT
mkdir -p "$fixtures/cpp" "$fixtures/rust" "$fixtures/mixed" "$fixtures/none"
: >"$fixtures/cpp/CMakeLists.txt"
: >"$fixtures/rust/Cargo.toml"
: >"$fixtures/mixed/CMakeLists.txt"
: >"$fixtures/mixed/Cargo.toml"

# A PATH with the tools the hooks use and no jq, to prove the guards do not depend on it.
nojq="$fixtures/nojq-bin"
mkdir -p "$nojq"
for t in bash sh cat sed head tail tr basename dirname awk grep cksum cut id mkdir rm paste wc sort uniq mktemp env pwd; do
  p=$(command -v "$t" 2>/dev/null) && [[ "$p" == /* ]] && ln -s "$p" "$nojq/$t"
done
hook_path=$PATH

CTX=none
CTX_DIR="$fixtures/none"
ctx() {
  CTX=$1
  CTX_DIR="$fixtures/$1"
}

active=1
# section <letter>: later cases run only when ONLY is empty or names the letter.
section() {
  case ",$only," in
    ",," | *",$1,"*) active=1 ;;
    *) active=0 ;;
  esac
}

fail() {
  failures=$((failures + 1))
  printf '   x   %s\n' "$1"
}

# skip <tool> <what was not checked>: counted and printed, never counted as a pass.
skip() {
  skipped=$((skipped + 1))
  case " $skipped_tools " in *" $1 "*) ;; *) skipped_tools="${skipped_tools:+$skipped_tools }$1" ;; esac
  printf '   -   skipped, %s is not installed: %s\n' "$1" "$2"
}

json_escape() {
  local s=${1//\\/\\\\}
  s=${s//\"/\\\"}
  s=${s//$'\t'/\\t}
  printf '%s' "${s//$'\n'/\\n}"
}

# run_hook <hook> : runs it with stdin as the payload, in the current context.
run_hook() {
  CLAUDE_PROJECT_DIR="$CTX_DIR" PATH="$hook_path" "$bash_bin" "$hooks/$1"
}

# expect <hook> block|allow <tool> <field> '<value>'
expect() {
  ((active)) || return 0
  local hook=$1 want=$2 tool=$3 field=$4 value=$5 got
  cases=$((cases + 1))
  if printf '{"tool_name":"%s","tool_input":{"%s":"%s"}}' "$tool" "$field" "$(json_escape "$value")" | run_hook "$hook" >/dev/null 2>&1; then got=allow; else got=block; fi
  if [[ $got != "$want" ]]; then
    fail "$hook should $want ($tool, $CTX repo$([[ $hook_path == "$nojq" ]] && printf ', no jq')): $value"
  fi
}
bash_guard() { expect pre-bash-guard.sh "$1" Bash command "$2"; }
billing() { expect claude-billing-guard.sh "$1" "$2" command "$3"; }
protect() { expect protect-sensitive-files.sh "$1" Edit file_path "$2"; }
# check <description> <command...>: one case that passes when the command succeeds.
check() {
  ((active)) || return 0
  local what=$1
  shift
  cases=$((cases + 1))
  "$@" || fail "$what"
}
contains() { [[ "$1" == *"$2"* ]]; }
lacks() { [[ "$1" != *"$2"* ]]; }
is_empty() { [[ -z "$1" ]]; }

# ── The cases of the bash guard that hold in every kind of repo ──
guard_shared() {
  bash_guard block 'git push --force'
  bash_guard block 'git push -f origin main'
  bash_guard block 'git reset --hard HEAD~1'
  bash_guard block 'git clean -fd'
  bash_guard block 'git checkout .'
  bash_guard allow 'git push origin feature/x'
  bash_guard allow 'git clean -nd'
  bash_guard block 'git push origin +main'
  bash_guard block 'git push origin :feature/x'
  bash_guard block 'git push --delete origin feature/x'
  bash_guard block 'git push -d origin feature/x'
  bash_guard block 'git push --mirror origin'
  bash_guard allow 'git push -u origin feature/x'
  bash_guard allow 'git push origin HEAD:refs/heads/feature/x'
  bash_guard allow 'git push --dry-run origin main'
  bash_guard block 'git restore .'
  bash_guard block 'git restore --staged --worktree .'
  bash_guard block 'git restore -SW .'
  bash_guard allow 'git restore --staged .'
  bash_guard block 'git branch -D feature/x'
  bash_guard block 'git branch --delete --force feature/x'
  bash_guard block 'git branch -df feature/x'
  bash_guard allow 'git branch -d feature/x'
  bash_guard allow 'git branch feature/y'
  # Multi-line commands, read without jq: a heredoc body is data even with backticks in it; a later line is a command.
  bash_guard allow $'node - <<\'EOF\'\nconst a = "`git push --force`";\nEOF'
  bash_guard block $'echo start\ngit push --force origin main'
  bash_guard block $'cat <<\'EOF\' > notes.txt\nrun `rm -rf src` only after review\nEOF\nrm -rf src'
  bash_guard block 'rm -rf /project'
  bash_guard block 'rm -rf src'
  bash_guard block 'sudo rm -rf /project'
  bash_guard block "bash -lc 'rm -rf /project'"
  bash_guard block 'ls | xargs rm -rf'
  bash_guard allow "grep -rn 'rm -rf' docs/"
  bash_guard allow 'echo "never run git push --force on main"'
  bash_guard allow 'kill 12345'
}

# ── The bash guard and C++ tools. Deleting a build directory is allowed here because the repo is C++. ──
guard_cpp() {
  bash_guard allow 'git restore src/main.cpp'
  bash_guard block 'rm -rf ../build'
  bash_guard block 'rm -rf ~/build'
  bash_guard block 'rm -rf build/../src'
  bash_guard block 'rm -rf $HOME/build'
  bash_guard allow 'rm -rf ./libs/core/build'
  bash_guard block 'pkill -f clang'
  bash_guard block 'killall cc1plus'
  bash_guard allow 'rm -rf build'
  bash_guard allow 'rm -rf ./build'
  bash_guard allow 'rm -rf cmake-build-debug'
  bash_guard allow 'rm -rf libs/core/build-asan'
  bash_guard allow 'rm -rf out'
  bash_guard block 'rm -rf include'
  bash_guard block 'rm -rf ~/.conan2'
  bash_guard block 'rm -rf ~/.conan2/p'
  bash_guard block 'rm -rf ~/.cache/vcpkg/archives'
  bash_guard block 'rm -r ~/.cache/ccache'
  bash_guard block 'rm -r ~/.ccache'
  bash_guard block 'rm -r $CCACHE_DIR'
  bash_guard block 'rm -rf ${CONAN_HOME}'
  bash_guard block 'rm -rf $VCPKG_ROOT/installed'
  bash_guard block 'cmake --install build'
  bash_guard block 'sudo cmake --install build'
  bash_guard allow 'cmake --install build --prefix ./stage'
  bash_guard allow 'cmake --install build --prefix=stage'
  bash_guard block 'cmake --build build --target install'
  bash_guard block 'cmake --build build -t install'
  bash_guard block 'cmake --build build --target=install'
  bash_guard allow 'cmake --build build --target clean'
  bash_guard allow 'cmake --build --preset dev'
  bash_guard allow 'cmake --preset dev'
  bash_guard allow 'cmake -S . -B build -G Ninja -DCMAKE_COMPILE_WARNING_AS_ERROR=ON'
  bash_guard allow 'cmake --fresh --preset dev'
  bash_guard block 'make install'
  bash_guard block 'sudo make install'
  bash_guard block 'ninja -C build install'
  bash_guard block 'ninja install/strip'
  bash_guard allow 'make -j8'
  bash_guard allow 'ninja -C build'
  bash_guard allow 'ninja -C build tests'
  bash_guard block 'ccache -C'
  bash_guard block 'ccache --clear'
  bash_guard allow 'ccache -s'
  bash_guard allow 'ccache -z'
  bash_guard allow 'ccache --show-config'
  bash_guard block 'conan upload "*" -r myremote --confirm'
  bash_guard allow 'conan upload hello -r myremote --dry-run'
  bash_guard allow 'conan install . --build=missing'
  bash_guard allow 'conan lock create .'
  bash_guard block 'vcpkg integrate install'
  bash_guard block 'vcpkg integrate remove'
  bash_guard allow 'vcpkg install'
  bash_guard allow 'ctest --preset dev --output-on-failure'
  bash_guard allow 'ctest --test-dir build --output-on-failure --no-tests=error'
  bash_guard allow 'clang-format --dry-run --Werror src/main.cpp'
  bash_guard allow 'clang-tidy -p build src/main.cpp'
  bash_guard allow 'echo make install'
  bash_guard allow 'grep -rn "cmake --install" docs/'
}

# ── The bash guard and Rust tools. Deleting target/ is allowed here because the repo is Rust. ──
guard_rust() {
  bash_guard allow 'git restore src/main.rs'
  bash_guard block 'rm -rf ../target'
  bash_guard block 'rm -rf ~/target'
  bash_guard block 'rm -rf target/../src'
  bash_guard block 'rm -rf $HOME/target'
  bash_guard allow 'rm -rf ./crates/core/target'
  bash_guard block 'pkill -f cargo'
  bash_guard block 'killall rustc'
  bash_guard allow 'rm -rf target'
  bash_guard allow 'rm -rf ./target'
  bash_guard allow 'rm -rf crates/app/target'
  bash_guard block 'rm -rf ~/.cargo'
  bash_guard block 'rm -rf ~/.cargo/registry'
  bash_guard block 'rm -r ~/.rustup'
  bash_guard block 'rm -r $CARGO_HOME'
  bash_guard block 'rm -rf ${RUSTUP_HOME}/toolchains'
  bash_guard block 'cargo publish'
  bash_guard block 'cargo publish -p my-crate'
  bash_guard block 'cargo +nightly publish'
  bash_guard block 'cargo --config net.offline=true publish'
  bash_guard block 'cd crates/app && cargo publish'
  bash_guard allow 'cargo publish --dry-run'
  bash_guard allow 'cargo publish -n'
  bash_guard allow 'cargo package --list'
  bash_guard block 'cargo yank --version 1.0.1'
  bash_guard block 'cargo owner --add someone'
  bash_guard block 'cargo login'
  bash_guard block 'cargo logout'
  bash_guard block 'rustup self uninstall'
  bash_guard block 'rustup self uninstall -y'
  bash_guard allow 'rustup update'
  bash_guard allow 'rustup show'
  bash_guard allow 'rustup component add clippy'
  bash_guard allow 'cargo build --release'
  bash_guard allow 'cargo test --workspace --all-features'
  bash_guard allow 'cargo test -- publish'
  bash_guard allow 'cargo clean'
  bash_guard allow 'cargo clippy --workspace --all-targets --all-features -- -D warnings'
  bash_guard allow 'CARGO_BUILD_WARNINGS=deny cargo clippy --workspace'
  bash_guard allow 'cargo fmt --all -- --check'
  bash_guard allow 'echo cargo publish'
  bash_guard allow 'grep -rn "cargo publish" docs/'
}

# ── What the repo's language allows: a build directory may be deleted only where it is build output ──
guard_gating() {
  ctx none
  bash_guard block 'rm -rf build'
  bash_guard block 'rm -rf target'
  bash_guard block 'rm -rf cmake-build-debug'
  bash_guard allow 'rm -rf node_modules'
  bash_guard allow 'rm -rf /tmp/scratch'
  bash_guard block 'git push --force'
  bash_guard block 'cargo publish'
  bash_guard block 'cmake --install build'
  bash_guard block 'conan upload "*" -r origin'
  bash_guard block 'rustup self uninstall'
  bash_guard block 'rm -rf ~/.cargo'
  bash_guard block 'rm -rf ~/.conan2'
  ctx cpp
  bash_guard allow 'rm -rf build'
  bash_guard block 'rm -rf target'
  bash_guard block 'cargo publish'
  bash_guard block 'rm -rf ~/.cargo'
  ctx rust
  bash_guard allow 'rm -rf target'
  bash_guard block 'rm -rf build'
  bash_guard block 'rm -rf out'
  bash_guard block 'conan upload "*" -r origin'
  bash_guard block 'make install'
  bash_guard block 'rm -rf ~/.conan2'
  ctx mixed
  bash_guard allow 'rm -rf build'
  bash_guard allow 'rm -rf target'
  bash_guard allow 'rm -rf crates/core/target libs/core/build'
}

billing_cases() {
  billing block Bash 'claude -p "summarise this repo"'
  billing block Bash 'claude plugin eval ./evals'
  billing block Bash 'claude setup-token'
  billing block Bash 'export ANTHROPIC_API_KEY=sk-test'
  billing block Bash 'curl https://api.anthropic.com/v1/messages'
  billing block Bash 'echo $ANTHROPIC_API_KEY'
  billing block PowerShell '$env:ANTHROPIC_API_KEY = "x"'
  billing block Bash "bash -c 'claude -p hi'"
  billing block Bash 'ls | xargs claude -p'
  billing allow Bash 'grep -rn "ANTHROPIC_API_KEY" kit/'
  billing allow Bash 'rg "api.anthropic.com" docs'
  billing allow Bash 'claude "/review"'
  billing allow Bash 'echo "never run claude -p in CI"'
  billing allow Bash 'ctest --preset dev  # not claude -p'
  billing allow Bash 'cargo publish --dry-run --token $CARGO_REGISTRY_TOKEN'
  billing allow Bash 'cargo test  # not claude -p'
  # The engine's own paid calls: an operator runs these themselves, an agent never does.
  billing block Bash 'brainiac provider live --host-config ~/.brainiac-host/host.json'
  billing block Bash 'brainiac provider smoke --profile openai'
  billing block Bash './target/release/brainiac provider live --request r.json'
  billing block Bash 'cargo run --locked --offline -- provider smoke --profile anthropic'
  billing block Bash "bash -c 'brainiac provider live'"
  billing allow Bash 'brainiac provider schema'
  billing allow Bash 'brainiac provider egress-check --file request.json'
  billing allow Bash 'brainiac provider wire-replay --transcript t.json'
  billing allow Bash 'grep -rn "provider live" docs/'
  billing allow Bash 'echo "the operator runs brainiac provider live"'
}

protect_cases() {
  protect block '.env'
  protect block 'config/.env.production'
  protect block 'certs/server.pem'
  protect block 'keys/signing.key'
  protect block '.git/config'
  protect block 'repo/.git/hooks/pre-commit'
  protect allow '.gitignore'
  protect allow 'docs/keys.md'
  protect block 'conan.lock'
  protect block 'CMakeUserPresets.json'
  protect block 'C:\src\app\CMakeUserPresets.json'
  protect allow 'CMakeLists.txt'
  protect allow 'CMakePresets.json'
  protect allow 'vcpkg.json'
  protect allow 'conanfile.py'
  protect allow 'src/main.cpp'
  protect allow 'include/app/env.hpp'
  protect allow '.clang-tidy'
  protect block 'Cargo.lock'
  protect block 'crates/app/Cargo.lock'
  protect block 'C:\Users\dev\.cargo\credentials.toml'
  protect block '/home/dev/.cargo/credentials'
  protect allow 'Cargo.toml'
  protect allow 'src/lib.rs'
  protect allow '.cargo/config.toml'
  protect allow 'rust-toolchain.toml'
  protect allow 'src/env.rs'
  # A path with a space is still one path.
  protect block 'my project/Cargo.lock'
  protect block 'my project/.env'
  protect allow 'my project/src/main.rs'
}

all_guard_cases() {
  local c
  for c in cpp rust mixed none; do
    ctx "$c"
    guard_shared
  done
  ctx cpp; guard_cpp
  ctx mixed; guard_cpp
  ctx rust; guard_rust
  ctx mixed; guard_rust
  guard_gating
  ctx none
  billing_cases
  protect_cases
}

# ── K: the helpers every hook builds on ──
section K
# langs_of <dir>: what lib/repo-lang.sh detects there, on one line.
langs_of() { "$bash_bin" -c 'source "$1/lib/repo-lang.sh"; repo_langs "$2" | tr "\n" " "' _ "$hooks" "$1" 2>/dev/null; }
check "repo-lang: a CMake repo is cpp" contains "[$(langs_of "$fixtures/cpp")]" '[cpp ]'
check "repo-lang: a Cargo repo is rust" contains "[$(langs_of "$fixtures/rust")]" '[rust ]'
check "repo-lang: a repo with both is both" contains "[$(langs_of "$fixtures/mixed")]" '[cpp rust ]'
check "repo-lang: a repo with neither is neither" contains "[$(langs_of "$fixtures/none")]" '[]'
for marker in CMakePresets.json meson.build conanfile.txt conanfile.py vcpkg.json; do
  mkdir -p "$fixtures/marker-$marker"
  : >"$fixtures/marker-$marker/$marker"
  check "repo-lang: $marker marks a C++ repo" contains "[$(langs_of "$fixtures/marker-$marker")]" '[cpp ]'
done
# The kit's lock file, when there is one, decides: it records what the user chose at install time.
mkdir -p "$fixtures/locked/.claude/brainiac" "$fixtures/locked-both/.claude/brainiac" "$fixtures/locked-bad/.claude/brainiac"
: >"$fixtures/locked/CMakeLists.txt"
printf '{\n  "schema": "brainiac-kit-lock/v1",\n  "languages": ["rust"]\n}\n' >"$fixtures/locked/.claude/brainiac/kit.lock.json"
printf '{"schema":"brainiac-kit-lock/v1","languages":["cpp","rust"]}\n' >"$fixtures/locked-both/.claude/brainiac/kit.lock.json"
: >"$fixtures/locked-bad/Cargo.toml"
printf '{"schema":"brainiac-kit-lock/v1"}\n' >"$fixtures/locked-bad/.claude/brainiac/kit.lock.json"
check "repo-lang: the lock file wins over the files in the repo" contains "[$(langs_of "$fixtures/locked")]" '[rust ]'
check "repo-lang: a lock file may name both languages" contains "[$(langs_of "$fixtures/locked-both")]" '[cpp rust ]'
check "repo-lang: a lock file without languages falls back to the files" contains "[$(langs_of "$fixtures/locked-bad")]" '[rust ]'
check "repo-lang: with no argument it reads CLAUDE_PROJECT_DIR" contains \
  "[$(CLAUDE_PROJECT_DIR="$fixtures/rust" "$bash_bin" -c 'source "$1/lib/repo-lang.sh"; repo_langs | tr "\n" " "' _ "$hooks" 2>/dev/null)]" '[rust ]'

# A project that has the kit copied in, and the same hooks loaded from somewhere else (a plugin).
kitproj="$fixtures/withkit"
mkdir -p "$kitproj/.claude/brainiac"
cp -R "$hooks" "$kitproj/.claude/hooks"
: >"$kitproj/Cargo.toml"
: >"$kitproj/.claude/brainiac/BRAINIAC.md"
ln -s "$kitproj" "$fixtures/withkit-link"
# mode_of <hooks dir> <project dir>: "copied" or "plugin", then "stands-down" when the copy should do nothing.
mode_of() {
  CLAUDE_PROJECT_DIR="$2" "$bash_bin" -c 'source "$1/lib/kit-mode.sh"; printf "%s" "$(kit_mode "$1/post-edit-format.sh")"; stands_down "$1/post-edit-format.sh" && printf " stands-down"' _ "$1" 2>/dev/null
}
check "kit-mode: hooks inside the project are the copied kit" contains "[$(mode_of "$kitproj/.claude/hooks" "$kitproj")]" '[copied]'
check "kit-mode: a symlinked path to the project is still the copied kit" contains "[$(mode_of "$fixtures/withkit-link/.claude/hooks" "$kitproj")]" '[copied]'
check "kit-mode: hooks elsewhere are a plugin, and stand down when the project has its own" contains "[$(mode_of "$hooks" "$kitproj")]" '[plugin stands-down]'
check "kit-mode: a plugin acts in a project without the kit" contains "[$(mode_of "$hooks" "$fixtures/cpp")]" '[plugin]'

# ── A to F: the guards ──
# run_guards sections|all: with "sections" each group is its own section (A to F); with "all" every
# group runs, which is how section N repeats them without jq.
run_guards() {
  local how=$1 c
  [[ $how == sections ]] && section A
  for c in cpp rust mixed none; do
    ctx "$c"
    guard_shared
  done
  [[ $how == sections ]] && section B
  ctx cpp; guard_cpp
  ctx mixed; guard_cpp
  [[ $how == sections ]] && section C
  ctx rust; guard_rust
  ctx mixed; guard_rust
  [[ $how == sections ]] && section D
  guard_gating
  [[ $how == sections ]] && section E
  ctx none; billing_cases
  [[ $how == sections ]] && section F
  ctx none; protect_cases
}
run_guards sections

# ── N: the same decisions with jq missing. A guard that needs jq to see the command guards nothing. ──
section N
hook_path=$nojq
run_guards all
hook_path=$PATH
ctx none

# ── G: the format hooks format only files that were formatted before the edit ──
# Stand-in formatters on PATH: a file "needs formatting" when it contains the word UNFORMATTED; the
# check form then exits 1, and the formatting form replaces the word. The stand-in rustfmt records
# the --edition it was given. This checks the hooks' decisions, not the formatters (section R does).
fmt_tmp="$fixtures/fmt"
mkdir -p "$fmt_tmp/bin" "$fmt_tmp/src"
cat >"$fmt_tmp/bin/clang-format" <<'STUB'
#!/usr/bin/env bash
file=${@: -1}
case " $* " in
  *" --dry-run "*) grep -q UNFORMATTED "$file" && exit 1; exit 0 ;;
  *" -i "*) new=$(sed 's/UNFORMATTED/formatted/g' "$file") && printf '%s\n' "$new" >"$file"; exit 0 ;;
esac
exit 0
STUB
cat >"$fmt_tmp/bin/rustfmt" <<'STUB'
#!/usr/bin/env bash
file=${@: -1}
edition=""
prev=""
for a in "$@"; do [[ $prev == --edition ]] && edition=$a; prev=$a; done
echo "$edition" >"$(dirname "$0")/last-edition"
case " $* " in
  *" --check "*) grep -q UNFORMATTED "$file" && exit 1; exit 0 ;;
esac
new=$(sed 's/UNFORMATTED/formatted/g' "$file") && printf '%s\n' "$new" >"$file"
exit 0
STUB
chmod +x "$fmt_tmp/bin/clang-format" "$fmt_tmp/bin/rustfmt"
fmt_hooks=$hooks
fmt_path="$fmt_tmp/bin:$PATH"
fmt_payload() { printf '{"tool_name":"%s","tool_input":{"file_path":"%s"}}' "$1" "$(json_escape "$2")"; }
fmt_pre() { fmt_payload "$1" "$2" | CLAUDE_PROJECT_DIR="$CTX_DIR" PATH="$fmt_path" TMPDIR="$fmt_tmp" "$bash_bin" "$fmt_hooks/pre-edit-format-snapshot.sh"; }
fmt_post() { fmt_payload "$1" "$2" | CLAUDE_PROJECT_DIR="$CTX_DIR" PATH="$fmt_path" TMPDIR="$fmt_tmp" "$bash_bin" "$fmt_hooks/post-edit-format.sh"; }
# expect_file <description> <file> <must contain>
expect_file() {
  ((active)) || return 0
  cases=$((cases + 1))
  grep -q "$3" "$2" 2>/dev/null || fail "format hooks: $1 (expected \"$3\" in $2)"
}
expect_edition() {
  ((active)) || return 0
  cases=$((cases + 1))
  local got
  got=$(cat "$fmt_tmp/bin/last-edition" 2>/dev/null)
  [[ $got == "$2" ]] || fail "format hooks: $1 (rustfmt got --edition \"$got\", expected \"$2\")"
}

section Gc
if ((active)); then
  # A formatted file that the edit leaves unformatted is formatted, and Claude is told.
  f="$fmt_tmp/src/clean.cpp"; echo 'int main() {}' >"$f"
  fmt_pre Edit "$f"; echo 'int UNFORMATTED;' >>"$f"; out=$(fmt_post Edit "$f")
  expect_file "a formatted file is formatted after the edit" "$f" 'int formatted;'
  check "format hooks: a message after clang-format changed the file" contains "$out" 'clang-format'
  check "format hooks: the message is PostToolUse context" contains "$out" '"hookEventName":"PostToolUse","additionalContext"'
  # A file that was not formatted before is left as the edit wrote it.
  f="$fmt_tmp/src/dirty.cpp"; echo 'int UNFORMATTED_OLD;' >"$f"
  fmt_pre Edit "$f"; echo 'int UNFORMATTED;' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "an unformatted file is not reformatted" "$f" 'int UNFORMATTED;'
  # A file the edit creates is formatted.
  f="$fmt_tmp/src/new.hpp"
  fmt_pre Write "$f"; echo 'int UNFORMATTED;' >"$f"; fmt_post Write "$f" >/dev/null
  expect_file "a new header is formatted" "$f" 'int formatted;'
  # Other files are not touched.
  f="$fmt_tmp/src/notes.txt"; echo 'x' >"$f"
  fmt_pre Edit "$f"; echo 'UNFORMATTED' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "a file that is neither C++ nor Rust is not formatted" "$f" 'UNFORMATTED'
  # The pre hook never blocks.
  check "pre-edit-format-snapshot.sh never returns non-zero" fmt_pre Edit "$fmt_tmp/src/dirty.cpp"
fi

section Gr
if ((active)); then
  # A package with its own edition: a formatted file is formatted after the edit, Claude is told.
  mkdir -p "$fmt_tmp/pkg/src"
  printf '[package]\nname = "pkg"\nversion = "0.1.0"\nedition = "2021"\n\n[[bin]]\nname = "x"\nedition = "2018"\n' >"$fmt_tmp/pkg/Cargo.toml"
  f="$fmt_tmp/pkg/src/lib.rs"; echo 'pub fn a() {}' >"$f"
  fmt_pre Edit "$f"; echo 'pub fn UNFORMATTED() {}' >>"$f"; out=$(fmt_post Edit "$f")
  expect_file "a formatted file is formatted after the edit" "$f" 'pub fn formatted'
  expect_edition "the [package] edition is used, not a target's" 2021
  check "format hooks: a message after rustfmt changed the file" contains "$out" 'rustfmt'
  check "format hooks: the message is PostToolUse context" contains "$out" '"hookEventName":"PostToolUse","additionalContext"'
  # A file that was not formatted before is left as the edit wrote it.
  f="$fmt_tmp/pkg/src/old.rs"; echo 'fn UNFORMATTED_OLD() {}' >"$f"
  fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "an unformatted file is not reformatted" "$f" 'fn UNFORMATTED()'
  # A workspace member that inherits its edition; a file the edit creates is formatted.
  mkdir -p "$fmt_tmp/ws/crates/member/src"
  printf '[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nedition = "2024"\n' >"$fmt_tmp/ws/Cargo.toml"
  printf '[package]\nname = "member"\nversion = "0.1.0"\nedition.workspace = true\n' >"$fmt_tmp/ws/crates/member/Cargo.toml"
  f="$fmt_tmp/ws/crates/member/src/new.rs"
  fmt_pre Write "$f"; echo 'fn UNFORMATTED() {}' >"$f"; fmt_post Write "$f" >/dev/null
  expect_file "a new file in a workspace member is formatted" "$f" 'fn formatted'
  expect_edition "edition.workspace = true reads [workspace.package]" 2024
  # A package with no edition key is edition 2015, whatever the workspace says.
  mkdir -p "$fmt_tmp/ws/crates/legacy/src"
  printf '[package]\nname = "legacy"\nversion = "0.1.0"\n' >"$fmt_tmp/ws/crates/legacy/Cargo.toml"
  f="$fmt_tmp/ws/crates/legacy/src/lib.rs"; echo 'fn a() {}' >"$f"
  fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_edition "a [package] without edition is 2015" 2015
  # A Rust file outside any crate is left alone.
  mkdir -p "$fmt_tmp/loose"
  f="$fmt_tmp/loose/script.rs"; echo 'fn a() {}' >"$f"
  fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "a file outside a crate is not formatted" "$f" 'fn UNFORMATTED()'
fi

section G
if ((active)); then
  # A path with spaces and a quote is one path, in both languages.
  mkdir -p "$fmt_tmp/my proj/it's src" "$fmt_tmp/my crate/src"
  f="$fmt_tmp/my proj/it's src/a b.cpp"; echo 'int main() {}' >"$f"
  fmt_pre Edit "$f"; echo 'int UNFORMATTED;' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "a C++ path with spaces and a quote is formatted" "$f" 'int formatted;'
  printf '[package]\nname = "c"\nversion = "0.1.0"\nedition = "2021"\n' >"$fmt_tmp/my crate/Cargo.toml"
  f="$fmt_tmp/my crate/src/a b.rs"; echo 'fn a() {}' >"$f"
  fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "a Rust path with spaces is formatted" "$f" 'fn formatted'
  # The post hook acts once per edit: a second run with no new snapshot changes nothing and says nothing.
  f="$fmt_tmp/src/twice.cpp"; echo 'int main() {}' >"$f"
  fmt_pre Edit "$f"; echo 'int UNFORMATTED;' >>"$f"; fmt_post Edit "$f" >/dev/null
  echo 'int UNFORMATTED;' >>"$f"; out=$(fmt_post Edit "$f")
  expect_file "a second post run without a snapshot leaves the file alone" "$f" 'int UNFORMATTED;'
  check "format hooks: a second post run says nothing" is_empty "$out"
  # No formatter on the machine: both hooks succeed, say nothing, change nothing.
  f="$fmt_tmp/src/noformatter.cpp"; echo 'int main() {}' >"$f"
  fmt_path=$nojq
  check "format hooks: the pre hook succeeds without a formatter" fmt_pre Edit "$f"
  echo 'int UNFORMATTED;' >>"$f"; out=$(fmt_post Edit "$f"); rc=$?
  fmt_path="$fmt_tmp/bin:$PATH"
  check "format hooks: the post hook succeeds without a formatter" [ "$rc" -eq 0 ]
  check "format hooks: the post hook says nothing without a formatter" is_empty "$out"
  expect_file "a file is left alone when there is no formatter" "$f" 'int UNFORMATTED;'
fi

# ── H: the test summary speaks up only for an empty run or failures ──
# expect_summary <want: silent|mentions:<text>> <command> <stdout>
summary_hooks=$hooks
summary_of() {
  printf '{"tool_name":"Bash","tool_input":{"command":"%s"},"tool_response":{"stdout":"%s","stderr":"","interrupted":false,"isImage":false}}' \
    "$(json_escape "$1")" "$(json_escape "$2")" | CLAUDE_PROJECT_DIR="$CTX_DIR" "$bash_bin" "$summary_hooks/post-test-summary.sh" 2>&1
}
expect_summary() {
  ((active)) || return 0
  local want=$1 out
  cases=$((cases + 1))
  out=$(summary_of "$2" "$3")
  case "$want" in
    silent) [[ -z "$out" ]] && return ;;
    mentions:*) [[ $out == *"${want#mentions:}"* && $out == *additionalContext* ]] && return ;;
  esac
  fail "post-test-summary.sh should be $want for: $2"
}
ctest_pass=$'Test project /w/build\n    Start 1: parse\n1/1 Test #1: parse ....   Passed    0.01 sec\n\n100% tests passed, 0 tests failed out of 1\n'
ctest_fail=$'Test project /w/build\n\n67% tests passed, 1 tests failed out of 3\n\nTotal Test time (real) =   0.03 sec\n\nThe following tests FAILED:\n\t  2 - decode_header (Failed)\nErrors while running CTest\n'
ctest_empty=$'Test project /w/build\nNo tests were found!!!\n'
cargo_pass=$'\nrunning 2 tests\ntest tests::a ... ok\ntest tests::b ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n   Doc-tests pkg\n\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n'
cargo_fail=$'\nrunning 2 tests\ntest tests::a ... ok\ntest tests::parse_rejects_empty ... FAILED\n\nfailures:\n\n---- tests::parse_rejects_empty stdout ----\nassertion failed\n\nfailures:\n    tests::parse_rejects_empty\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n'
cargo_empty=$'\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s\n\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n'
section Hc
expect_summary silent 'ctest --test-dir build --output-on-failure' "$ctest_pass"
expect_summary 'mentions:decode_header' 'ctest --preset default' "$ctest_fail"
expect_summary 'mentions:no tests' 'ctest --test-dir build' "$ctest_empty"
expect_summary silent 'cmake --build build' "$ctest_fail"
section Hr
expect_summary silent 'cargo test --workspace' "$cargo_pass"
expect_summary 'mentions:tests::parse_rejects_empty' 'cargo test' "$cargo_fail"
expect_summary 'mentions:no test at all' 'cargo test parse_' "$cargo_empty"
expect_summary silent 'cargo build --release' "$cargo_fail"
section H
# A mixed repo runs both in one command: each tool's result is reported.
expect_summary 'mentions:decode_header' 'ctest --test-dir build; cargo test' "$ctest_fail$cargo_fail"
expect_summary 'mentions:tests::parse_rejects_empty' 'ctest --test-dir build; cargo test' "$ctest_fail$cargo_fail"
expect_summary 'mentions:tests::parse_rejects_empty' 'ctest --test-dir build && cargo test' "$ctest_pass$cargo_fail"
expect_summary silent 'ctest --test-dir build && cargo test' "$ctest_pass$cargo_pass"

# ── I: the session context: the rules that must survive compaction, for the repo's language ──
# session_out <hooks dir> <project dir> <startup|compact>
session_out() {
  printf '{"session_id":"s","hook_event_name":"SessionStart","source":"%s"}' "$3" | CLAUDE_PROJECT_DIR="$2" "$bash_bin" "$1/session-context.sh" 2>&1
}
section I
if ((active)); then
  out=$(session_out "$kitproj/.claude/hooks" "$kitproj" compact)
  check "session context: after compaction the copied kit restores the rules" contains "$out" 'BRAINIAC CONTEXT RESTORED'
  check "session context: it is SessionStart context" contains "$out" '"hookEventName":"SessionStart","additionalContext"'
  check "session context: the git rule is there" contains "$out" 'No git command'
  check "session context: the billing rule is there" contains "$out" 'No Claude API'
  check "session context: a Rust repo gets the Rust commands" contains "$out" 'cargo test'
  check "session context: a Rust repo does not get the C++ commands" lacks "$out" 'ctest'
  check "session context: the copied kit says nothing about a plugin directory" lacks "$out" 'Brainiac kit files'
  check "session context: the copied kit is silent at startup (its rules load from .claude/rules)" is_empty "$(session_out "$kitproj/.claude/hooks" "$kitproj" startup)"
  out=$(session_out "$hooks" "$fixtures/cpp" startup)
  check "session context: a plugin gives the rules at startup" contains "$out" 'No git command'
  check "session context: a plugin says where the kit files are" contains "$out" "Brainiac kit files: ${hooks%/hooks}"
  check "session context: a C++ repo gets the C++ commands" contains "$out" 'ctest'
  check "session context: a C++ repo does not get the Rust commands" lacks "$out" 'cargo test'
  out=$(session_out "$hooks" "$fixtures/none" startup)
  check "session context: an unknown repo gets both languages (C++)" contains "$out" 'ctest'
  check "session context: an unknown repo gets both languages (Rust)" contains "$out" 'cargo test'
  out=$(session_out "$hooks" "$fixtures/mixed" compact)
  check "session context: a plugin restores the rules after compaction" contains "$out" 'BRAINIAC CONTEXT RESTORED'
  check "session context: a mixed repo gets both languages" contains "$out" 'cargo test'
  cases=$((cases + 1))
  if grep -qE '(^|[^[:alnum:]_-])git[[:space:]]+-' "$hooks/session-context.sh"; then fail "session-context.sh runs git; it must not"; fi
fi

# ── J: the kit loaded as a plugin while the project also has its own copy ──
# Claude Code runs both copies of each hook, in parallel. The guards both run (two blocks are
# harmless, a missed block is not); every other hook acts in the project's copy only.
git_ask() { printf '{"tool_name":"Bash","tool_input":{"command":"%s"}}' "$(json_escape "$3")" | CLAUDE_PROJECT_DIR="$2" "$bash_bin" "$1/pre-bash-guard.sh" 2>/dev/null; }
section J
if ((active)); then
  check "two copies: the plugin copy of the context hook is silent (compact)" is_empty "$(session_out "$hooks" "$kitproj" compact)"
  check "two copies: the plugin copy of the context hook is silent (startup)" is_empty "$(session_out "$hooks" "$kitproj" startup)"
  CTX_DIR=$kitproj
  f="$kitproj/src/lib.rs"; mkdir -p "$kitproj/src"; printf '[package]\nname = "k"\nversion = "0.1.0"\nedition = "2021"\n' >"$kitproj/Cargo.toml"; echo 'fn a() {}' >"$f"
  fmt_hooks=$hooks
  fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; out=$(fmt_post Edit "$f")
  expect_file "two copies: the plugin copy of the format hooks leaves the file alone" "$f" 'fn UNFORMATTED()'
  check "two copies: the plugin copy of the format hooks says nothing" is_empty "$out"
  fmt_hooks="$kitproj/.claude/hooks"
  fmt_pre Edit "$f"; out=$(fmt_post Edit "$f")
  expect_file "two copies: the project copy does not format a file that was unformatted before" "$f" 'fn UNFORMATTED()'
  echo 'fn a() {}' >"$f"; fmt_pre Edit "$f"; echo 'fn UNFORMATTED() {}' >>"$f"; fmt_post Edit "$f" >/dev/null
  expect_file "two copies: the project copy formats" "$f" 'fn formatted'
  fmt_hooks=$hooks
  summary_hooks=$hooks
  check "two copies: the plugin copy of the test summary is silent" is_empty "$(summary_of 'cargo test' "$cargo_fail")"
  summary_hooks="$kitproj/.claude/hooks"
  check "two copies: the project copy of the test summary speaks" contains "$(summary_of 'cargo test' "$cargo_fail")" 'parse_rejects_empty'
  summary_hooks=$hooks
  # The guards never stand down.
  bash_guard block 'git push --force'
  billing block Bash 'claude -p hi'
  protect block '.env'
  ctx none
  # git needs the user's approval. A copied kit asks through settings.json; a plugin cannot ship
  # settings, so its guard asks instead. It asks for the command word git, never for the text "git".
  ask='"permissionDecision":"ask"'
  check "git approval: a plugin asks before git status" contains "$(git_ask "$hooks" "$fixtures/cpp" 'git status')" "$ask"
  check "git approval: the ask is a PreToolUse decision with a reason" contains "$(git_ask "$hooks" "$fixtures/cpp" 'git status')" '"hookEventName":"PreToolUse"'
  check "git approval: a plugin asks for git inside a longer command" contains "$(git_ask "$hooks" "$fixtures/cpp" 'ls && git log --oneline')" "$ask"
  check "git approval: a plugin asks for git behind a wrapper" contains "$(git_ask "$hooks" "$fixtures/cpp" "bash -c 'git add -A'")" "$ask"
  check "git approval: text that mentions git is not a git command" is_empty "$(git_ask "$hooks" "$fixtures/cpp" 'echo git status')"
  check "git approval: searching for the word git is not a git command" is_empty "$(git_ask "$hooks" "$fixtures/cpp" 'grep -rn git README.md')"
  check "git approval: a command without git is not asked about" is_empty "$(git_ask "$hooks" "$fixtures/cpp" 'cargo build')"
  check "git approval: a forbidden git command is blocked, not asked about" is_empty "$(git_ask "$hooks" "$fixtures/cpp" 'git push --force')"
  check "git approval: the plugin copy does not ask when the project's settings already do" is_empty "$(git_ask "$hooks" "$kitproj" 'git status')"
  check "git approval: the copied kit leaves asking to settings.json" is_empty "$(git_ask "$kitproj/.claude/hooks" "$kitproj" 'git status')"
fi

# ── R: the real tools accept what the hooks pass them ──
section R
if ((active)); then
  real_tmp="$fixtures/real"
  mkdir -p "$real_tmp/crate/src" "$real_tmp/cxx"
  fmt_path=$PATH
  ctx none
  if command -v rustfmt >/dev/null 2>&1; then
    printf '[package]\nname = "real"\nversion = "0.1.0"\nedition = "2021"\n' >"$real_tmp/crate/Cargo.toml"
    f="$real_tmp/crate/src/lib.rs"; printf 'pub fn a() {}\n' >"$f"
    fmt_pre Edit "$f"; printf 'pub fn  b( ){}\n' >>"$f"; fmt_post Edit "$f" >/dev/null
    expect_file "the real rustfmt formats an edited file" "$f" '^pub fn b() {}$'
  else
    skip rustfmt "the options the format hooks pass to rustfmt"
  fi
  if command -v clang-format >/dev/null 2>&1; then
    printf 'BasedOnStyle: LLVM\n' >"$real_tmp/cxx/.clang-format"
    f="$real_tmp/cxx/a.cpp"; printf 'int main() { return 0; }\n' >"$f"
    fmt_pre Edit "$f"; printf 'int  x ;\n' >>"$f"; fmt_post Edit "$f" >/dev/null
    expect_file "the real clang-format formats an edited file" "$f" '^int x;$'
  else
    skip clang-format "the options the format hooks pass to clang-format"
  fi
  if command -v jq >/dev/null 2>&1; then
    check "the session context is valid JSON" jq -e '.hookSpecificOutput.additionalContext | length > 100' <<<"$(session_out "$hooks" "$fixtures/mixed" compact)" >/dev/null
    check "the test summary is valid JSON" jq -e '.hookSpecificOutput.additionalContext' <<<"$(summary_of 'cargo test' "$cargo_fail")" >/dev/null
    check "the git approval is valid JSON" jq -e '.hookSpecificOutput.permissionDecision == "ask"' <<<"$(git_ask "$hooks" "$fixtures/cpp" 'git status')" >/dev/null
  else
    skip jq "that the hooks' messages are valid JSON"
  fi
  fmt_path="$fmt_tmp/bin:$PATH"
fi

note=""
((skipped > 0)) && note=", $skipped skipped ($skipped_tools not installed)"
if ((failures > 0)); then
  echo "   hook check: $failures of $cases case(s) failed$note"
  exit 1
fi
echo "   hook check: $cases cases OK$note"
