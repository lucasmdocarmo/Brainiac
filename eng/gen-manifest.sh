#!/usr/bin/env bash
# Writes kit/manifest.json: every file of the kit, who owns it (core, cpp or rust) and what kind
# of file it is, plus the groups of reference files that are copies of each other on purpose.
# It is the list an installer needs to copy one language or both (the `brainiac kit` commands
# planned in docs/roadmap.md will read it); eng/check-kit.sh fails when it is stale.
#   bash eng/gen-manifest.sh           write kit/manifest.json
#   bash eng/gen-manifest.sh --check   exit 1 when the file on disk differs from what would be written
# The owner of a file follows from where it is and what it is called:
#   rules/cpp/, brainiac/cpp.md, templates/cpp/, commands and agents named cpp-*, and every skill
#   that is not a Rust skill                                        -> cpp
#   rules/rust/, brainiac/rust.md, templates/rust/, rust-* commands and agents, lib/crate-edition.sh,
#   and the skills named rust-*, *-rust and *-rust-*                -> rust
#   everything else                                                 -> core
# No jq: the JSON is written with printf, and paths in the kit contain no quote or backslash.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
kit="$repo/kit"
out="$kit/manifest.json"

version=$(sed -n '/^\[package\]/,/^\[/s/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$repo/Cargo.toml" | head -1)
[[ -n "$version" ]] || { echo "gen-manifest: no [package] version in Cargo.toml" >&2; exit 1; }

owner_of() {
  case $1 in
    .claude/rules/cpp/* | .claude/brainiac/cpp.md | templates/cpp/* | .claude/commands/cpp-* | .claude/agents/cpp-*) echo cpp ;;
    .claude/rules/rust/* | .claude/brainiac/rust.md | templates/rust/* | .claude/commands/rust-* | .claude/agents/rust-* | .claude/hooks/lib/crate-edition.sh) echo rust ;;
    .claude/skills/rust-* | .claude/skills/*-rust/* | .claude/skills/*-rust-*) echo rust ;;
    .claude/skills/*) echo cpp ;;
    *) echo core ;;
  esac
}

kind_of() {
  case $1 in
    .claude/rules/*) echo rule ;;
    .claude/hooks/lib/*) echo hook-lib ;;
    .claude/hooks/*.sh) echo hook ;;
    .claude/hooks/*) echo hook-config ;;
    .claude/settings.json) echo settings ;;
    .claude/brainiac/*) echo foundation ;;
    .claude/skills/*) echo skill ;;
    .claude/commands/*) echo command ;;
    .claude/agents/*) echo agent ;;
    .claude/knowledge/*) echo decision ;;
    .claude/fixes/*) echo fix ;;
    .claude/.claude-plugin/*) echo plugin ;;
    templates/*) echo template ;;
    repo/*) echo pointer ;;
    *) echo other ;;
  esac
}

generate() {
  printf '{\n  "schema": "brainiac-kit-manifest/v1",\n  "version": "%s",\n  "files": [\n' "$version"
  local first=1 path
  while IFS= read -r path; do
    ((first)) || printf ',\n'
    first=0
    printf '    { "path": "%s", "owner": "%s", "kind": "%s" }' "$path" "$(owner_of "$path")" "$(kind_of "$path")"
  done < <(cd "$kit" && find . -type f ! -name manifest.json ! -name .DS_Store | sed 's|^\./||' | LC_ALL=C sort)
  printf '\n  ],\n  "sharedCopies": [\n'
  first=1
  local line name skill sep
  while IFS= read -r line; do
    case "$line" in '' | '#'*) continue ;; esac
    set -- $line
    name=$1
    shift
    ((first)) || printf ',\n'
    first=0
    printf '    { "name": "%s", "paths": [' "$name"
    sep=""
    for skill in "$@"; do
      printf '%s".claude/skills/%s/references/%s"' "$sep" "$skill" "$name"
      sep=", "
    done
    printf '] }'
  done <"$repo/eng/shared-copies.txt"
  printf '\n  ]\n}\n'
}

if [[ "${1:-}" == --check ]]; then
  [[ -f "$out" ]] || { echo "gen-manifest: kit/manifest.json is missing" >&2; exit 1; }
  if generate | cmp -s - "$out"; then exit 0; fi
  echo "gen-manifest: kit/manifest.json is stale" >&2
  exit 1
fi
generate >"$out"
echo "   wrote kit/manifest.json: $(grep -c '"path"' "$out") files, $(grep -c '"name"' "$out") shared-copy groups"
