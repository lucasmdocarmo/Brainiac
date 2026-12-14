#!/usr/bin/env bash
# Shared helper: how this copy of the kit is loaded, decided from where the running script is.
#
#   source "$(dirname "$0")/lib/kit-mode.sh"
#   kit_mode "$0"         prints "copied" when the script is the project's own
#                         <project>/.claude/hooks/<name>, and "plugin" otherwise
#   stands_down "$0"      true when this is a plugin copy and the project has its own copy of the
#                         same hook: the project's copy does the work, this one does nothing
#   kit_root "$0"         the directory that holds hooks/, rules/, skills/ for this copy
#
# Why it exists: with the kit installed as a plugin and also copied into the project, Claude Code
# runs both copies of every hook, in parallel. A file must be formatted once and context injected
# once, so hooks that act call `stands_down "$0" && exit 0` first. The three guards never stand
# down: two blocks are harmless and a missed block is not.
# The decision uses the script's location and never CLAUDE_PLUGIN_ROOT, which is documented for
# plugin hooks only; a hook wired through settings.json may or may not see it.

_kit_real() { (cd "$1" 2>/dev/null && pwd -P); }

kit_mode() {
  local here proj
  here=$(_kit_real "$(dirname "$1")") || { printf plugin; return 0; }
  proj=$(_kit_real "${CLAUDE_PROJECT_DIR:-.}/.claude/hooks") || { printf plugin; return 0; }
  if [[ "$here" == "$proj" ]]; then printf copied; else printf plugin; fi
}

stands_down() {
  [[ "$(kit_mode "$1")" == plugin && -f "${CLAUDE_PROJECT_DIR:-.}/.claude/hooks/$(basename "$1")" ]]
}

kit_root() { _kit_real "$(dirname "$1")/.."; }
