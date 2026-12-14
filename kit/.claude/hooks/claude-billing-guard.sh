#!/usr/bin/env bash
# PreToolUse (Bash, PowerShell): no Claude API or Claude Console billing.
#
# Billing a Claude API or Claude Console account is not authorized. Work stays inside the interactive
# Claude Code session the user started (their subscription); nothing here may start paid usage on its own.
# Blocked, whatever else is configured:
#   - calls to the Claude API or Console (api.anthropic.com, console.anthropic.com);
#   - commands that set, export or read an Anthropic API key or auth token (ANTHROPIC_API_KEY,
#     ANTHROPIC_AUTH_TOKEN, CLAUDE_CODE_OAUTH_TOKEN, CLAUDE_API_KEY);
#   - headless or batch Claude runs started from a command: `claude -p` / `--print`, `claude plugin eval`,
#     `claude setup-token`, and the same through npx.
# Searching text for those names is not using them: a command whose program is a search tool (grep, rg,
# findstr, Select-String, git grep...) may mention them, so secret scans work, but it may not expand the
# key ($ANTHROPIC_API_KEY, ${...}, %...%, $env:...), which would print it.
# The Brainiac engine can call a model provider itself, with the operator's own account:
# `brainiac provider live` and `brainiac provider smoke` (also through `cargo run -- provider ...`).
# The operator runs those by hand; an agent never does, so both are blocked here. The offline
# provider commands (schema, egress-check, wire-replay and the rest) spend nothing and are allowed.
# Each segment of the command (split on unquoted ; | & ( ) and newlines) is judged on its own.
# Exit 2 with the reason on stderr = blocked; exit 0 = no opinion.

source "$(dirname "$0")/lib/hook-input.sh"
HOOK_INPUT=$(cat)
COMMAND=$(hook_field "$HOOK_INPUT" command)
[[ -z "$COMMAND" ]] && exit 0

block() {
  echo "BLOCKED: $1 Billing a Claude API or Claude Console account is not authorized: work inside this interactive session only." >&2
  exit 2
}

block_provider() {
  echo "BLOCKED: '$1' starts a paid model call. The operator runs this themselves, with their own host configuration; an agent never starts paid model usage." >&2
  exit 2
}

KEY_NAMES='ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|CLAUDE_CODE_OAUTH_TOKEN|CLAUDE_API_KEY'
# Expansions that read a key's value: $NAME, ${NAME}, %NAME%, $env:NAME (any case, as PowerShell allows).
KEY_EXPANSION="(\\\$\\{?|%|\\\$[eE][nN][vV]:)($KEY_NAMES)"

# One segment per line at unquoted ; & | newline ( ) ` and $( ; quoted text stays inside its segment,
# and a # comment ends the line. Heredoc bodies are not
# stripped: each body line is judged like a command, so writing a key into a file stays blocked.
segments() {
  awk '
    {
      line = $0; out = ""
      for (i = 1; i <= length(line); i++) {
        c = substr(line, i, 1)
        if (q != "") { out = out c; if (c == q) q = ""; continue }
        if (c == "\047" || c == "\"") { q = c; out = out c; continue }
        if (c == "#" && (i == 1 || substr(line, i - 1, 1) ~ /[ \t;&|(]/)) break
        if (c ~ /[;&|()`]/ || (c == "$" && substr(line, i + 1, 1) == "(")) { print out; out = ""; continue }
        out = out c
      }
      if (q == "") { print out; out = "" } else { out = out " " }
    }
    END { if (out != "") print out }
  '
}

is_search() {
  case "$1" in
    grep | egrep | fgrep | rg | ag | ack | findstr | select-string | sls) return 0 ;;
    git) [[ "$2" == grep ]] ;;
    *) return 1 ;;
  esac
}

# A headless run inside a shell string: bash -c 'claude -p ...', pwsh -Command "claude --print ...".
INLINE_HEADLESS='(^|[^[:alnum:]_.-])claude(\.exe)?["'"'"']?[[:space:]]+([^;|&]*[[:space:]])?(-p|--print|plugin[[:space:]]+eval|setup-token|--api-key)([[:space:]"'"'"']|$)'

# The engine's paid commands inside a shell string: bash -c 'brainiac provider live ...'.
INLINE_PROVIDER='(^|[^[:alnum:]_.-])brainiac["'"'"']?[[:space:]]+provider[[:space:]]+(live|smoke)([[:space:]"'"'"']|$)'
PROVIDER_PAID='[[:space:]]provider[[:space:]]+(live|smoke)[[:space:]]'

normalize() { # a command word -> its bare, lower-case program name: "/usr/bin/Claude.exe" -> claude
  local w=${1//\\//}
  w=${w//[\"\']/}
  w=${w##*/}
  printf '%s' "${w%.exe}" | tr '[:upper:]' '[:lower:]'
}

while IFS= read -r segment; do
  read -ra words <<<"$segment"
  ((${#words[@]})) || continue
  i=0
  while ((i < ${#words[@]})) && [[ "${words[i]}" =~ ^[A-Za-z_][A-Za-z0-9_]*= || "${words[i]}" == "&" ]]; do i=$((i + 1)); done
  ((i < ${#words[@]})) || i=0 # a segment that is only assignments (FOO=x) is judged as a whole below
  cmd=$(normalize "${words[i]}")
  # Wrappers that run the next word as the command (sudo claude -p, env FOO=1 claude -p, xargs claude -p).
  while [[ $cmd =~ ^(sudo|env|nohup|command|exec|time|nice|xargs)$ ]]; do
    i=$((i + 1))
    while ((i < ${#words[@]})) && [[ "${words[i]}" == -* || "${words[i]}" =~ ^[A-Za-z_][A-Za-z0-9_]*= ]]; do i=$((i + 1)); done
    ((i < ${#words[@]})) || break
    cmd=$(normalize "${words[i]}")
  done
  rest=" ${words[*]:i+1} "

  if [[ $cmd =~ ^(bash|sh|zsh|dash|pwsh|powershell|cmd)$ && "$segment" =~ $INLINE_HEADLESS ]]; then
    block "Headless or batch Claude runs ('claude -p', 'claude plugin eval', 'claude setup-token') can bill a Claude API or Console account."
  fi

  if [[ $cmd =~ ^(bash|sh|zsh|dash|pwsh|powershell|cmd)$ && "$segment" =~ $INLINE_PROVIDER ]]; then
    block_provider "brainiac provider ${BASH_REMATCH[2]}"
  fi
  if [[ $cmd == brainiac && "$rest" =~ $PROVIDER_PAID ]]; then
    block_provider "brainiac provider ${BASH_REMATCH[1]}"
  fi
  if [[ $cmd == cargo && "$rest" == *" run "* && "$rest" == *" -- "* && "${rest#* -- }" =~ ^provider[[:space:]]+(live|smoke)[[:space:]] ]]; then
    block_provider "cargo run -- provider ${BASH_REMATCH[1]}"
  fi

  if is_search "$cmd" "${words[i + 1]:-}"; then
    if [[ "$segment" =~ $KEY_EXPANSION ]]; then
      block "This command reads an Anthropic API key or token."
    fi
  else
    case "$segment" in
      *api.anthropic.com* | *console.anthropic.com*)
        block "This command calls the Claude API or Console." ;;
    esac
    if [[ "$segment" =~ $KEY_NAMES ]]; then
      block "This command uses an Anthropic API key or token."
    fi
  fi

  # Headless Claude runs: the segment's command word is claude, claude.exe or npx @anthropic-ai/claude-code.
  if [[ $cmd == npx || $cmd == bunx || $cmd == pnpx ]]; then
    [[ "$rest" == *"@anthropic-ai/claude-code"* ]] || continue
    cmd=claude
  fi
  [[ $cmd == claude ]] || continue
  case "$rest" in
    *" -p "* | *" --print "* | *" plugin eval "* | *" setup-token "* | *" --api-key "*)
      block "Headless or batch Claude runs ('claude -p', 'claude plugin eval', 'claude setup-token') can bill a Claude API or Console account." ;;
  esac
done < <(printf '%s\n' "$COMMAND" | segments)

exit 0
