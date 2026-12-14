#!/usr/bin/env bash
# Pre-Bash Guard — Block destructive operations
# PreToolUse (Bash). One guard for C++ repos, Rust repos and repos with both.
#
# What it blocks is the same everywhere: destructive git, recursive force-deletes outside build
# output, deleting a package cache every project shares, installing outside the repo, publishing
# or uploading packages, and killing processes by name. What it lets through depends on the repo:
# `rm -rf build` is build output in a C++ repo and `rm -rf target` in a Rust repo, and each is
# allowed only there (lib/repo-lang.sh decides which kind of repo this is).
#
# Inspects the Bash tool command before execution. Reads CLAUDE_TOOL_INPUT when set,
# otherwise the PreToolUse payload on stdin — current Claude Code passes hook data on
# stdin as JSON, not via CLAUDE_TOOL_INPUT, so without the stdin path the guard would
# see an empty command and never block. The command field is parsed with jq so escaped
# quotes inside the command don't truncate it; when jq is unavailable, a sed extraction
# pulls the command field instead of matching against the whole payload (grepping the
# raw JSON blocked on matches in *other* fields, e.g. a description mentioning
# "git reset --hard"). The sed program is an extended regular expression (-E), which GNU
# and BSD sed both accept: the basic-expression form with \| is GNU-only, and on macOS it
# extracted nothing, so the guard saw no command and allowed everything.
#
# When the kit is loaded as a plugin and the project has no copy of it, this guard also asks
# the user before any git command (a copied kit asks through settings.json, which a plugin
# cannot ship). The ask happens only after every block rule has passed.
#
# The command itself is then parsed into segments and matched on each segment's
# COMMAND WORD, never on the raw text: a dangerous string sitting in a quoted
# argument, a comment, or a heredoc body is data, not an instruction. Rationale
# and the process for adding a rule: knowledge/decisions/007-command-word-guard.md
#
# Exit 2 = block the command, exit 0 = allow. Block reasons go to stderr — on exit 2
# Claude Code feeds stderr (not stdout) back to Claude.

COMMAND="${CLAUDE_TOOL_INPUT:-}"

if [[ -z "$COMMAND" ]] && [[ ! -t 0 ]]; then
  STDIN=$(cat)
  if command -v jq >/dev/null 2>&1; then
    COMMAND=$(printf '%s' "$STDIN" | jq -r '.tool_input.command // empty' 2>/dev/null) || true
  fi
  if [[ -z "$COMMAND" ]]; then
    # No jq: extract the "command" value with sed. Stops at the first unescaped
    # quote, so escaped quotes truncate the tail — acceptable, since truncation
    # only risks under-matching the tail of unusual commands, not blocking on
    # unrelated payload fields.
    COMMAND=$(printf '%s' "$STDIN" | sed -nE 's/.*"command"[[:space:]]*:[[:space:]]*"((\\.|[^"\\])*)".*/\1/p' | head -1) || true
    # sed leaves the JSON escapes in place. Decode the ones a command uses, so a multi-line
    # command has real newlines (heredoc bodies are then recognised as data, and each line is a
    # segment) exactly as with jq. `\\` goes through a placeholder so `\\n` stays a backslash and n.
    if [[ -n "$COMMAND" ]]; then
      COMMAND=${COMMAND//\\\\/$'\x01'}
      COMMAND=${COMMAND//\\n/$'\n'}
      COMMAND=${COMMAND//\\t/$'\t'}
      COMMAND=${COMMAND//\\\"/\"}
      COMMAND=${COMMAND//\\\//\/}
      COMMAND=${COMMAND//$'\x01'/\\}
    fi
  fi
  [[ -z "$COMMAND" ]] && COMMAND="$STDIN"
fi

# ── The repo's language, and how this copy of the kit is loaded ─────
source "$(dirname "$0")/lib/repo-lang.sh"
source "$(dirname "$0")/lib/kit-mode.sh"
REPO_CPP=0
REPO_RUST=0
while IFS= read -r lang; do
  case $lang in
    cpp) REPO_CPP=1 ;;
    rust) REPO_RUST=1 ;;
  esac
done < <(repo_langs)
GIT_SEEN=0          # set when a segment's command word is git and no rule blocked it

# ── Parsing ─────────────────────────────────────────────────────────
# Characters that end an ordinary run of text. Everything else is copied
# into the current word verbatim, so the scan jumps between metacharacters
# instead of walking the string one character at a time.
META=$'[\\\\ \t\n\'"&|;<>#$`(){}]'
RS=$'\x1e'          # marks a segment boundary in the WORDS stream
MAX_DEPTH=4         # recursion limit for sh -c and $(...) bodies

# Drop heredoc bodies. `python3 - <<'PY' ... PY` feeds a script to a command;
# those lines are data and must never be read as commands.
HEREDOC_STRIPPED=""
strip_heredocs() {
  local text=$1 line trimmed delim=""
  local hd_re='<<-?[[:space:]]*["'\'']?([A-Za-z_][A-Za-z0-9_]*)'
  HEREDOC_STRIPPED=""
  while IFS= read -r line || [[ -n "$line" ]]; do
    if [[ -n "$delim" ]]; then
      trimmed=${line#"${line%%[![:space:]]*}"}
      [[ "$line" == "$delim" || "$trimmed" == "$delim" ]] && delim=""
      continue
    fi
    HEREDOC_STRIPPED+="$line"$'\n'
    [[ "$line" =~ $hd_re ]] && delim=${BASH_REMATCH[1]}
  done <<<"$text"
}

# Split a command string into words grouped into segments. Honors single
# quotes, double quotes, backslash escapes and comments; discards redirection
# operators and their targets; records $(...) and `...` bodies in SUBCOMMANDS
# so they can be scanned as commands in their own right.
#
# The string is split on whitespace first and only then scanned character by
# character. Consuming a whole command one character at a time re-slices the
# remainder on every step, which is quadratic — a 24KB command took ~7s. The
# shell does the whitespace split in C, so the character scan only ever runs
# over one short piece, and quoted state carries across pieces in _quote.
WORDS=()
SUBCOMMANDS=()
_word=""
_have=0
_drop=0
_quote=""
_skip_line=0
_subst=0     # open $( ) nesting depth
_subst_buf="" # body of the substitution being collected
_tick=0      # inside a `...` substitution

_end_word() {
  ((_have)) || return 0
  if ((_drop)); then _drop=0; else WORDS+=("$_word"); fi
  _word=""
  _have=0
}

_end_segment() {
  _end_word
  ((${#WORDS[@]} == 0)) && return 0
  [[ ${WORDS[${#WORDS[@]} - 1]} == "$RS" ]] || WORDS+=("$RS")
}

# Scan one whitespace-free piece, continuing any quote left open by the last.
_consume() {
  local s=$1 chunk c nx
  while [[ -n "$s" ]]; do
    # A substitution body is a command in its own right; collect it whole,
    # across whitespace and lines, and hand it back for a separate scan.
    if ((_subst > 0)); then
      chunk=${s%%[()]*}
      if [[ "$chunk" == "$s" ]]; then
        _subst_buf+="$s"
        s=""
      else
        _subst_buf+="$chunk"
        s=${s#"$chunk"}
        c=${s:0:1}
        s=${s:1}
        if [[ "$c" == '(' ]]; then
          _subst=$((_subst + 1))
          _subst_buf+='('
        else
          _subst=$((_subst - 1))
          if ((_subst == 0)); then
            SUBCOMMANDS+=("$_subst_buf")
            _subst_buf=""
            _word+='$(...)'
            _have=1
          else
            _subst_buf+=')'
          fi
        fi
      fi
      continue
    fi
    if ((_tick)); then
      if [[ "$s" == *'`'* ]]; then
        _subst_buf+=${s%%\`*}
        s=${s#*\`}
        SUBCOMMANDS+=("$_subst_buf")
        _subst_buf=""
        _tick=0
      else
        _subst_buf+="$s"
        s=""
      fi
      continue
    fi
    if [[ "$_quote" == "'" ]]; then
      if [[ "$s" == *"'"* ]]; then
        _word+=${s%%\'*}
        s=${s#*\'}
        _quote=""
      else
        _word+="$s"
        s=""
      fi
      _have=1
      continue
    fi
    if [[ "$_quote" == '"' ]]; then
      chunk=${s%%[\\\"]*}
      if [[ "$chunk" == "$s" ]]; then
        _word+="$s"
        s=""
      else
        _word+="$chunk"
        s=${s#"$chunk"}
        if [[ ${s:0:1} == '"' ]]; then
          s=${s:1}
          _quote=""
        else
          nx=${s:1:1}
          case $nx in
            '"' | '\' | '$' | '`') _word+="$nx" ;;
            *) _word+="\\$nx" ;;
          esac
          s=${s:2}
        fi
      fi
      _have=1
      continue
    fi

    chunk=${s%%$META*}
    if [[ "$chunk" == "$s" ]]; then
      _word+="$chunk"
      _have=1
      return 0
    fi
    if [[ -n "$chunk" ]]; then
      _word+="$chunk"
      _have=1
    fi
    s=${s#"$chunk"}
    c=${s:0:1}
    s=${s:1}

    case $c in
      "'" | '"')
        _quote=$c
        _have=1
        ;;
      '\')
        # A trailing backslash continues the line; otherwise the next
        # character is literal.
        if [[ -n "$s" ]]; then
          _word+="${s:0:1}"
          s=${s:1}
          _have=1
        fi
        ;;
      '#')
        # A comment only starts where a word starts.
        if ((_have)); then
          _word+='#'
        else
          _skip_line=1
          return 0
        fi
        ;;
      '$')
        if [[ ${s:0:1} == '(' ]]; then
          s=${s:1}
          _subst=1
          _subst_buf=""
        else
          _word+='$'
          _have=1
        fi
        ;;
      '`')
        _tick=1
        _subst_buf=""
        ;;
      '<' | '>')
        # An fd prefix (the 2 in 2>&1) belongs to the operator, not to a word.
        [[ "$_word" =~ ^[0-9]+$ ]] && { _word=""; _have=0; }
        _end_word
        while [[ ${s:0:1} == '<' || ${s:0:1} == '>' || ${s:0:1} == '&' ]]; do s=${s:1}; done
        _drop=1
        ;;
      ';' | '&' | '|')
        _end_segment
        ;;
      '(' | ')' | '{' | '}')
        # Grouping only where a command word would stand.
        if ((_have)); then
          _word+="$c"
        else
          _end_segment
        fi
        ;;
    esac
  done
}

tokenize() {
  local line piece first_line=1 first_piece
  local -a pieces=()
  WORDS=()
  SUBCOMMANDS=()
  _word=""
  _have=0
  _drop=0
  _quote=""
  _subst=0
  _subst_buf=""
  _tick=0

  while IFS= read -r line || [[ -n "$line" ]]; do
    if ((first_line)); then
      first_line=0
    elif ((_subst > 0 || _tick)); then
      _subst_buf+=$'\n'
    elif [[ -n "$_quote" ]]; then
      _word+=$'\n' # a newline inside quotes is text, not a separator
    else
      _end_segment
    fi
    _skip_line=0
    first_piece=1
    IFS=$' \t' read -ra pieces <<<"$line"
    for piece in "${pieces[@]}"; do
      if ((first_piece)); then
        first_piece=0
      elif ((_subst > 0 || _tick)); then
        _subst_buf+=" "
      elif [[ -n "$_quote" ]]; then
        _word+=" "
      else
        _end_word
      fi
      _consume "$piece"
      ((_skip_line)) && break
    done
  done <<<"$1"
  # An unterminated substitution is still a command worth scanning.
  [[ -n "$_subst_buf" ]] && SUBCOMMANDS+=("$_subst_buf")
  _end_word
}

# Reduce a command word to its base name, so /bin/rm and C:\tools\rm.exe both
# read as rm.
BASE=""
basecmd() {
  local w=${1//\\//}
  w=${w##*/}
  w=${w%.exe}
  BASE=${w%.cmd}
}

block() {
  echo "BLOCKED: $1" >&2
  exit 2
}

# ── Rules ───────────────────────────────────────────────────────────

# Recursive rm onto a package/tool cache shared by every project on the
# machine, whether or not -f was passed.
is_shared_cache() {
  local t=${1//\\//}
  t=${t%/}
  [[ -n "$HOME" ]] && t=${t/#"$HOME"/'~'}
  t=${t/#'$HOME'/'~'}
  t=${t/#'${HOME}'/'~'}
  local cache_re='^(~/(\.conan2?|\.ccache|\.cache/(vcpkg|ccache)|Library/Caches/ccache|AppData/(Local|Roaming)/(vcpkg|ccache)|\.cargo|\.rustup)|\$\{?(CONAN_HOME|CCACHE_DIR|VCPKG_ROOT|VCPKG_DEFAULT_BINARY_CACHE|VCPKG_DOWNLOADS|CARGO_HOME|RUSTUP_HOME)\}?)(/.*)?$'
  [[ "$t" =~ $cache_re ]]
}

# The targets rm -rf may have without a prompt: build output and scratch space.
# Which directory names are build output depends on the repo: build, build-*, cmake-build-*, out
# and .vs in a C++ repo; target in a Rust repo; both sets in a repo with both; neither in a repo
# the guard cannot classify. A directory called `build` in a Rust repo is somebody's source.
# Relative and ./-prefixed paths are allowed (./build, crates/app/target); absolute paths are
# not, except /tmp.
is_safe_target() {
  local t=${1%/}
  # A `..` component, a home-relative path or a variable can point anywhere: never safe.
  [[ "/$t/" == */../* ]] && return 1
  [[ "$t" == "~"* || "$t" == '$'* ]] && return 1
  local names='node_modules'
  ((REPO_CPP)) && names="$names|build|build-[A-Za-z0-9_.-]+|cmake-build-[A-Za-z0-9_.-]+|out|\\.vs"
  ((REPO_RUST)) && names="$names|target"
  local safe_re="^(\\./)?([^/][^[:space:]]*/)?($names)\$"
  [[ "$t" =~ $safe_re ]] && return 0
  [[ "$t" == /tmp || "$t" == /tmp/* ]] && return 0
  return 1
}

check_git() {
  local -a a=("$@")
  local i=0 sub="" t
  while ((i < ${#a[@]})); do
    case ${a[i]} in
      -C | -c) i=$((i + 2)) ;;
      -*) i=$((i + 1)) ;;
      *) sub=${a[i]}; break ;;
    esac
  done
  local -a args=("${a[@]:i+1}")
  case $sub in
    push)
      for t in "${args[@]}"; do
        case $t in
          --force | --force-*) block "Force push detected. Use regular push or discuss with the user first." ;;
          --delete | --mirror | --prune) block "git push $t deletes branches or tags on the remote. Discuss with the user first." ;;
          --*) ;;
          -*f*) block "Force push detected. Use regular push or discuss with the user first." ;;
          -*d*) block "git push -d deletes branches or tags on the remote. Discuss with the user first." ;;
          +*) block "A '+' refspec ('$t') is a force push. Use regular push or discuss with the user first." ;;
          :*) block "A refspec with an empty source ('$t') deletes that ref on the remote. Discuss with the user first." ;;
        esac
      done
      ;;
    reset)
      for t in "${args[@]}"; do
        [[ "$t" == --hard ]] && block "git reset --hard will discard all uncommitted changes. Discuss with the user first."
      done
      ;;
    clean)
      for t in "${args[@]}"; do
        case $t in
          --force) block "git clean -f will permanently delete untracked files. Discuss with the user first." ;;
          --*) ;;
          -*f*) block "git clean -f will permanently delete untracked files. Discuss with the user first." ;;
        esac
      done
      ;;
    checkout)
      for t in "${args[@]}"; do
        [[ "$t" == "." ]] && block "git checkout . will discard all unstaged changes. Discuss with the user first."
      done
      ;;
    restore)
      # `git restore --staged .` only unstages; any other form with `.` discards working-tree changes.
      local staged=0 worktree=0 whole=0
      for t in "${args[@]}"; do
        case $t in
          --staged) staged=1 ;;
          --worktree) worktree=1 ;;
          --*) ;;
          -*)
            [[ "$t" == *S* ]] && staged=1
            [[ "$t" == *W* ]] && worktree=1
            ;;
          . | :/) whole=1 ;;
        esac
      done
      if ((whole)) && { ((!staged)) || ((worktree)); }; then
        block "git restore . will discard all unstaged changes. Discuss with the user first."
      fi
      ;;
    branch)
      # -D, or --delete with --force, deletes a branch even when its commits are merged nowhere.
      local del=0 force=0
      for t in "${args[@]}"; do
        case $t in
          --delete) del=1 ;;
          --force) force=1 ;;
          --*) ;;
          -*)
            [[ "$t" == *D* ]] && { del=1; force=1; }
            [[ "$t" == *d* ]] && del=1
            [[ "$t" == *f* ]] && force=1
            ;;
        esac
      done
      ((del && force)) && block "git branch -D deletes a branch even if its commits are not merged anywhere. Discuss with the user first."
      ;;
  esac
}

check_rm() {
  local rec=0 force=0 only_targets=0 t
  local -a targets=()
  for t in "$@"; do
    if ((only_targets)); then
      targets+=("$t")
      continue
    fi
    case $t in
      --) only_targets=1 ;;
      --recursive) rec=1 ;;
      --force) force=1 ;;
      --*) ;;
      -*)
        [[ "$t" == *[rR]* ]] && rec=1
        [[ "$t" == *f* ]] && force=1
        ;;
      *) targets+=("$t") ;;
    esac
  done
  ((rec)) || return 0
  for t in "${targets[@]}"; do
    is_shared_cache "$t" &&
      block "recursive delete of the shared package cache '$t'. Every project on this machine builds from it: it holds downloaded and prebuilt packages, cached compilations, installed toolchains or registry tokens. Discuss with the user first."
  done
  ((force)) || return 0
  # No visible target means the paths arrive from somewhere the guard cannot
  # read: xargs stdin, or find's {} placeholder (dropped as grouping by the
  # tokenizer). A bare `rm -rf` does nothing, so blocking it costs nothing.
  ((${#targets[@]})) ||
    block "rm -rf with targets supplied by xargs or find -exec. The guard cannot see what will be deleted — list the paths explicitly."
  for t in "${targets[@]}"; do
    is_safe_target "$t" ||
      block "rm -rf detected in a project directory. Verify the target path is intentional."
  done
}

# Build and package-manager commands that reach beyond this repo: installing
# into a system prefix, emptying a compiler cache every project shares,
# uploading packages, and changing user-wide build integration.
check_cmake() {
  local -a a=("$@")
  local i=0 install=0 prefix=0 t
  while ((i < ${#a[@]})); do
    t=${a[i]}
    case $t in
      --install) install=1 ;;
      --prefix | --prefix=*) prefix=1 ;;
      --target | -t)
        [[ "${a[i + 1]:-}" == install ]] &&
          block "building the 'install' target writes to the configured install prefix, which defaults to a system directory. Use 'cmake --install <build-dir> --prefix <dir inside the repo>' instead."
        ;;
      --target=install)
        block "building the 'install' target writes to the configured install prefix, which defaults to a system directory. Use 'cmake --install <build-dir> --prefix <dir inside the repo>' instead."
        ;;
    esac
    i=$((i + 1))
  done
  ((install && !prefix)) &&
    block "cmake --install without --prefix writes to the configured install prefix, which defaults to a system directory (/usr/local, or Program Files on Windows). Pass --prefix with a directory inside the repo, or discuss with the user first."
  return 0
}

# make install / ninja install: the same install step, reached through the build tool.
check_build_tool() {
  local tool=$1 t
  shift
  for t in "$@"; do
    [[ "$t" == install || "$t" == install/* ]] &&
      block "'$tool install' writes to the configured install prefix, which defaults to a system directory. Use 'cmake --install <build-dir> --prefix <dir inside the repo>' instead."
  done
  return 0
}

check_ccache() {
  local t
  for t in "$@"; do
    case $t in
      --clear) block "ccache --clear removes every cached compilation for every project on this machine. Discuss with the user first." ;;
      --*) ;;
      -*C*) block "ccache -C removes every cached compilation for every project on this machine. Discuss with the user first." ;;
    esac
  done
  return 0
}

check_conan() {
  local -a a=("$@")
  local i=0 t
  while ((i < ${#a[@]})) && [[ "${a[i]}" == -* ]]; do i=$((i + 1)); done
  [[ "${a[i]:-}" == upload ]] || return 0
  for t in "${a[@]:i+1}"; do
    [[ "$t" == --dry-run ]] && return 0
  done
  block "conan upload publishes recipes and binaries to a remote that other people build from. The user uploads; use 'conan upload --dry-run' to check."
}

check_vcpkg() {
  local -a a=("$@")
  local i=0
  while ((i < ${#a[@]})) && [[ "${a[i]}" == -* ]]; do i=$((i + 1)); done
  if [[ "${a[i]:-}" == integrate && ("${a[i + 1]:-}" == install || "${a[i + 1]:-}" == remove) ]]; then
    block "vcpkg integrate ${a[i + 1]} changes the user-wide MSBuild integration for every project on this machine. Discuss with the user first."
  fi
  return 0
}

# kill is fine against a PID the agent already holds. It is not fine against a
# process it has to go looking for — on a shared machine that reaps somebody
# else's build, test run or editor.
check_kill() {
  local -a a=("$@")
  local i=0 t
  local pid_re='^[0-9]+$'
  local var_re='^\$\{?[A-Za-z_][A-Za-z0-9_]*\}?$'
  while ((i < ${#a[@]})); do
    t=${a[i]}
    i=$((i + 1))
    case $t in
      -s | --signal | -n | -q) i=$((i + 1)); continue ;;
      -*) continue ;;
      %*) continue ;;
    esac
    [[ "$t" =~ $pid_re ]] && continue
    [[ "$t" =~ $var_re ]] && continue
    block "kill targets '$t' rather than a numeric PID. On a shared machine that can reap another agent's or developer's processes — resolve the PID first and kill that."
  done
}

# Cargo and rustup commands that reach beyond this repo: a published crate
# version is permanent, registry tokens are the user's, and rustup's own
# uninstall removes every toolchain on the machine.
check_cargo() {
  local -a a=("$@")
  local i=0 sub="" t dry=0
  while ((i < ${#a[@]})); do
    case ${a[i]} in
      --config | -C | -Z | --color | --explain) i=$((i + 2)) ;;
      -* | +*) i=$((i + 1)) ;;
      *) sub=${a[i]}; break ;;
    esac
  done
  case $sub in
    publish)
      for t in "${a[@]:i+1}"; do
        [[ "$t" == --dry-run || "$t" == -n ]] && dry=1
      done
      ((dry)) ||
        block "cargo publish uploads a crate version that can never be overwritten or deleted (only yanked). The user publishes; use 'cargo publish --dry-run' to check the package."
      ;;
    yank | owner)
      block "cargo $sub changes a published crate on the registry for every user of it. Discuss with the user first."
      ;;
    login | logout)
      block "cargo $sub writes or removes the user's registry token. The user runs it in their own terminal."
      ;;
  esac
}

check_rustup() {
  local -a a=("$@")
  local i=0
  while ((i < ${#a[@]})) && [[ "${a[i]}" == -* || "${a[i]}" == +* ]]; do i=$((i + 1)); done
  if [[ "${a[i]:-}" == self && "${a[i + 1]:-}" == uninstall ]]; then
    block "rustup self uninstall removes rustup, every installed toolchain and the Cargo home for every project on this machine. Discuss with the user first."
  fi
}

# Wrappers that build a command out of their own arguments. Without these the
# guard would read `xargs rm -rf .` as a run of xargs and wave it through.
check_wrapper() {
  local cmd=$1 depth=$2
  shift 2
  local -a a=("$@")
  local i=0
  case $cmd in
    xargs)
      while ((i < ${#a[@]})); do
        case ${a[i]} in
          -0 | -r | -t | -p | --null | --no-run-if-empty | --verbose) i=$((i + 1)) ;;
          -[InPsLad] | --arg-file | --replace | --max-args | --max-procs | --delimiter) i=$((i + 2)) ;;
          -*) i=$((i + 1)) ;;
          *) break ;;
        esac
      done
      ;;
    timeout)
      while ((i < ${#a[@]})); do
        case ${a[i]} in
          -s | -k | --signal | --kill-after) i=$((i + 2)) ;;
          -*) i=$((i + 1)) ;;
          *) i=$((i + 1)); break ;; # the duration
        esac
      done
      ;;
    find)
      local -a nested=()
      while ((i < ${#a[@]})); do
        case ${a[i]} in
          -exec | -execdir | -ok | -okdir)
            i=$((i + 1))
            nested=()
            while ((i < ${#a[@]})) && [[ "${a[i]}" != ';' && "${a[i]}" != '+' ]]; do
              nested+=("${a[i]}")
              i=$((i + 1))
            done
            ((${#nested[@]})) && check_segment "$depth" "${nested[@]}"
            ;;
          *) i=$((i + 1)) ;;
        esac
      done
      return 0
      ;;
  esac
  ((i < ${#a[@]})) && check_segment "$depth" "${a[@]:i}"
  return 0
}

check_segment() {
  local depth=$1
  shift
  local -a a=("$@")
  local i=0 sub_re='^[A-Za-z_][A-Za-z0-9_]*='

  # Leading VAR=value assignments are not the command.
  while ((i < ${#a[@]})) && [[ "${a[i]}" =~ $sub_re ]]; do i=$((i + 1)); done

  # Neither are the wrappers that run one.
  while ((i < ${#a[@]})); do
    basecmd "${a[i]}"
    case $BASE in
      sudo | command | env | nohup | exec | doas)
        i=$((i + 1))
        while ((i < ${#a[@]})); do
          case ${a[i]} in
            -u | -g | --user | --group | --unset) i=$((i + 2)) ;;
            -*) i=$((i + 1)) ;;
            *)
              [[ "${a[i]}" =~ $sub_re ]] || break
              i=$((i + 1))
              ;;
          esac
        done
        ;;
      *) break ;;
    esac
  done

  ((i < ${#a[@]})) || return 0
  basecmd "${a[i]}"
  local cmd=$BASE
  local -a args=("${a[@]:i+1}")

  case $cmd in
    git)
      check_git "${args[@]}"
      GIT_SEEN=1
      ;;
    rm) check_rm "${args[@]}" ;;
    cmake) check_cmake "${args[@]}" ;;
    make | gmake | ninja | nmake | mingw32-make) check_build_tool "$cmd" "${args[@]}" ;;
    ccache) check_ccache "${args[@]}" ;;
    conan) check_conan "${args[@]}" ;;
    vcpkg) check_vcpkg "${args[@]}" ;;
    cargo) check_cargo "${args[@]}" ;;
    rustup) check_rustup "${args[@]}" ;;
    kill) check_kill "${args[@]}" ;;
    xargs | timeout | find) check_wrapper "$cmd" "$depth" "${args[@]}" ;;
    pkill | killall)
      block "$cmd matches processes by name or pattern, so it reaps every match on the machine — including another agent's or developer's. Resolve the PID you mean and kill that."
      ;;
    sh | bash | zsh | dash | ksh | busybox)
      # -c takes the next word as a command string. The flag is often combined
      # (-lc, -cx, -ec), so match any short cluster containing c rather than an
      # exact "-c" — otherwise the guard is one letter away from being bypassed.
      local j=0
      while ((j < ${#args[@]})); do
        case ${args[j]} in
          --) break ;;
          --command) scan_command "${args[j + 1]}" "$((depth + 1))"; break ;;
          --*) ;;
          -*c*) scan_command "${args[j + 1]}" "$((depth + 1))"; break ;;
        esac
        j=$((j + 1))
      done
      ;;
  esac
}

scan_command() {
  local cmdline=$1 depth=${2:-0}
  [[ -z "$cmdline" ]] && return 0
  ((depth > MAX_DEPTH)) && return 0

  strip_heredocs "$cmdline"
  tokenize "$HEREDOC_STRIPPED"
  local -a words=("${WORDS[@]}")
  local -a subs=("${SUBCOMMANDS[@]}")
  local -a seg=()
  local w

  for w in "${words[@]}" "$RS"; do
    if [[ "$w" == "$RS" ]]; then
      ((${#seg[@]})) && check_segment "$depth" "${seg[@]}"
      seg=()
    else
      seg+=("$w")
    fi
  done

  # A command substitution runs a command too.
  for w in "${subs[@]}"; do
    scan_command "$w" "$((depth + 1))"
  done
}

scan_command "$COMMAND" 0

# Nothing was blocked. In plugin mode, git still needs the user's approval: ask for it.
if ((GIT_SEEN)) && [[ "$(kit_mode "$0")" == plugin ]] && ! stands_down "$0"; then
  printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"Brainiac: git commands need your approval."}}\n'
fi

exit 0
