#!/usr/bin/env bash
# PreToolUse (Edit|Write): note whether a C, C++ or Rust file is already formatted, so
# post-edit-format.sh formats it after the edit only when that keeps the diff to the edit itself.
# The file's extension picks the formatter: clang-format with the repo's .clang-format for C and
# C++, rustfmt with the crate's edition and the repo's rustfmt.toml for Rust.
# Never blocks: every path exits 0.
#
# State per file, in a private temporary directory, as "<state> <formatter> [edition]":
#   new    the file does not exist yet (a Write that creates it)
#   clean  the formatter would change nothing
#   dirty  the formatter would change something, or could not run (no change after the edit)
# C and C++: with --fallback-style=none, a file with no .clang-format above it counts as clean and
# is never changed: the repo has no style to apply.
# Rust: a file outside any crate (no Cargo.toml decides its edition) is left alone.

source "$(dirname "$0")/lib/kit-mode.sh"
stands_down "$0" && exit 0

source "$(dirname "$0")/lib/hook-input.sh"
HOOK_INPUT=$(cat)
FILE_PATH=$(hook_field "$HOOK_INPUT" file_path)
[[ -z "$FILE_PATH" ]] && exit 0

case "$FILE_PATH" in
  *.cpp | *.cc | *.cxx | *.c++ | *.cppm | *.ixx | *.c | *.h | *.hh | *.hpp | *.hxx | *.h++ | *.ipp | *.inl | *.tpp) FORMATTER=clang-format ;;
  *.rs) FORMATTER=rustfmt ;;
  *) exit 0 ;;
esac

command -v "$FORMATTER" >/dev/null 2>&1 || exit 0

source "$(dirname "$0")/lib/format-state.sh"
STATE_FILE=$(format_state_file "$FILE_PATH") || exit 0

if [[ $FORMATTER == clang-format ]]; then
  if [[ ! -e "$FILE_PATH" ]]; then
    echo "new clang-format" >"$STATE_FILE"
  elif clang-format --dry-run --Werror --fallback-style=none "$FILE_PATH" >/dev/null 2>&1; then
    echo "clean clang-format" >"$STATE_FILE"
  else
    echo "dirty clang-format" >"$STATE_FILE"
  fi
  exit 0
fi

source "$(dirname "$0")/lib/crate-edition.sh"
EDITION=$(crate_edition "$FILE_PATH") || exit 0

if [[ ! -e "$FILE_PATH" ]]; then
  echo "new rustfmt $EDITION" >"$STATE_FILE"
elif rustfmt --check --edition "$EDITION" "$FILE_PATH" >/dev/null 2>&1; then
  echo "clean rustfmt $EDITION" >"$STATE_FILE"
else
  echo "dirty rustfmt $EDITION" >"$STATE_FILE"
fi
exit 0
