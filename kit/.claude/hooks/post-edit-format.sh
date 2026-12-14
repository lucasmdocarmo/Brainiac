#!/usr/bin/env bash
# PostToolUse (Edit|Write): format an edited C, C++ or Rust file, but only when
# pre-edit-format-snapshot.sh found it already formatted (or the edit created it). A file that was
# not formatted before is left as the edit wrote it, so the diff holds only the change that was
# asked for (the coding-style rules: format only the lines you change).
# C and C++ use clang-format with the repo's .clang-format; Rust uses rustfmt with the crate's
# edition and the repo's rustfmt.toml. rustfmt also formats the out-of-line modules a file declares
# (`mod name;`); the snapshot checked those too, so they change only if they were formatted already.
# Never blocks: the tool has already run. Tells Claude when it changed the file.
# Acts once per edit: the snapshot is deleted as it is read.

source "$(dirname "$0")/lib/kit-mode.sh"
stands_down "$0" && exit 0

source "$(dirname "$0")/lib/hook-input.sh"
source "$(dirname "$0")/lib/format-state.sh"
HOOK_INPUT=$(cat)
FILE_PATH=$(hook_field "$HOOK_INPUT" file_path)
[[ -z "$FILE_PATH" ]] && exit 0

STATE_FILE=$(format_state_file "$FILE_PATH") || exit 0
[[ -f "$STATE_FILE" ]] || exit 0
read -r STATE FORMATTER EDITION <"$STATE_FILE"
rm -f "$STATE_FILE"

[[ "$STATE" == clean || "$STATE" == new ]] || exit 0
[[ -f "$FILE_PATH" ]] || exit 0

say() {
  printf '{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":%s}}\n' "$(json_string "$1")"
  exit 0
}

case "$FORMATTER" in
  clang-format)
    command -v clang-format >/dev/null 2>&1 || exit 0
    # Already formatted after the edit: nothing to do, nothing to say.
    clang-format --dry-run --Werror --fallback-style=none "$FILE_PATH" >/dev/null 2>&1 && exit 0
    if clang-format -i --fallback-style=none "$FILE_PATH" >/dev/null 2>&1; then
      say "clang-format reformatted $FILE_PATH with the repo's .clang-format after this edit (the file was formatted before it). Read the file again before editing it further."
    fi
    say "clang-format could not format $FILE_PATH after this edit; the file is as the edit left it. Check the repo's .clang-format and the clang-format version."
    ;;
  rustfmt)
    [[ "$EDITION" =~ ^[0-9]{4}$ ]] || exit 0
    command -v rustfmt >/dev/null 2>&1 || exit 0
    rustfmt --check --edition "$EDITION" "$FILE_PATH" >/dev/null 2>&1 && exit 0
    if rustfmt --edition "$EDITION" "$FILE_PATH" >/dev/null 2>&1; then
      say "rustfmt (edition $EDITION, the repo's rustfmt.toml) reformatted $FILE_PATH after this edit; the file was formatted before it. Read the file again before editing it further."
    fi
    say "rustfmt could not format $FILE_PATH after this edit (edition $EDITION); the file is as the edit left it. A parse error is the usual cause: run cargo check."
    ;;
esac
exit 0
