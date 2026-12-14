#!/usr/bin/env bash
# Shared helper for the format hooks: where the pre-edit state of a file is kept.
#
#   source "$(dirname "$0")/lib/format-state.sh"
#   STATE_FILE=$(format_state_file "$FILE_PATH") || exit 0
#
# One small file per edited path, in a directory under $TMPDIR (or /tmp) owned by this user and
# readable by nobody else. Nothing is written inside the repository.

format_state_file() {
  local path=$1 base dir key
  base=${TMPDIR:-/tmp}
  dir="$base/brainiac-format-$(id -u 2>/dev/null || echo user)"
  if [[ ! -d "$dir" ]]; then
    (umask 077 && mkdir -p "$dir") 2>/dev/null || return 1
  fi
  [[ -O "$dir" && -w "$dir" ]] || return 1
  key=$(printf '%s' "$path" | cksum | cut -d' ' -f1)
  printf '%s/%s' "$dir" "$key"
}
