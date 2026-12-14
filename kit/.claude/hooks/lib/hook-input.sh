#!/usr/bin/env bash
# Shared helper for Brainiac hooks: read a field from the hook's stdin JSON, and write a JSON string.
# Uses jq when present, otherwise a sed extraction (jq is not installed everywhere, e.g. Git Bash
# on Windows). The sed program is an extended regular expression (-E): GNU and BSD sed both accept
# it. The basic-expression form with \| is GNU-only and extracts nothing on macOS.
#
#   source "$(dirname "$0")/lib/hook-input.sh"
#   HOOK_INPUT=$(cat)
#   FILE_PATH=$(hook_field "$HOOK_INPUT" file_path)     # .tool_input.file_path
#   SOURCE=$(hook_top_field "$HOOK_INPUT" source)       # .source

# _hook_extract <json> <jq path> <field name>
_hook_extract() {
  local json=$1 path=$2 field=$3 value=""
  if command -v jq >/dev/null 2>&1; then
    value=$(printf '%s' "$json" | jq -r "$path // empty" 2>/dev/null) || value=""
  fi
  if [[ -z "$value" ]]; then
    value=$(printf '%s' "$json" | sed -nE "s/.*\"$field\"[[:space:]]*:[[:space:]]*\"((\\\\.|[^\"\\\\])*)\".*/\1/p" | head -1)
    value=${value//\\\"/\"}   # JSON-escaped quotes back to plain quotes
    value=${value//\\\\/\\}
  fi
  printf '%s' "$value"
}

# hook_field <json> <field>: a field of tool_input, with Windows separators normalised so the
# pattern checks in the hooks are uniform.
hook_field() {
  local value
  value=$(_hook_extract "$1" ".tool_input.$2" "$2")
  printf '%s' "${value//\\//}"
}

# hook_top_field <json> <field>: a top-level field of the payload (source, hook_event_name).
hook_top_field() { _hook_extract "$1" ".$2" "$2"; }

# json_string <text>: the text as a JSON string literal, quotes included.
json_string() {
  local s=${1//\\/\\\\}
  s=${s//\"/\\\"}
  s=${s//$'\t'/\\t}
  s=${s//$'\r'/}
  printf '"%s"' "${s//$'\n'/\\n}"
}
