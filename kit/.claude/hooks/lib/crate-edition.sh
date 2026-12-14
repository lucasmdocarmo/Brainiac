#!/usr/bin/env bash
# Shared helper for the format hooks: the Rust edition of the crate a file belongs to, read the way
# Cargo reads it, so rustfmt parses and formats the file as `cargo fmt` would. Run directly,
# rustfmt assumes edition 2015 unless told otherwise (rustfmt Configurations.md, `edition`).
#
#   source "$(dirname "$0")/lib/crate-edition.sh"
#   EDITION=$(crate_edition "$FILE_PATH") || exit 0
#
# Walks up from the file to the nearest Cargo.toml with a [package] table and reads its `edition`.
# `edition.workspace = true` (or `edition = { workspace = true }`) continues to the nearest manifest
# above (or the same one) whose [workspace.package] table sets `edition`. A [package] with no
# edition key is edition 2015 (the Cargo Book, "The edition field"). Fails when nothing decides it.

# package_edition <Cargo.toml>: a year, "inherit", "2015" for a [package] without the key, or
# nothing when the manifest has no [package] table.
package_edition() {
  awk '
    /^[[:space:]]*\[/ {
      section = $0
      gsub(/[[:space:]]/, "", section)
      if (section == "[package]") in_package = 1
      next
    }
    section == "[package]" && /^[[:space:]]*edition[[:space:]]*(\.[[:space:]]*workspace|=[[:space:]]*\{[^}]*workspace)/ {
      print "inherit"; done = 1; exit
    }
    section == "[package]" && /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"[0-9][0-9][0-9][0-9]"/ {
      year = $0; sub(/^[^"]*"/, "", year); sub(/".*$/, "", year)
      print year; done = 1; exit
    }
    END { if (!done && in_package) print "2015" }' "$1"
}

# workspace_edition <Cargo.toml>: the year in its [workspace.package] table, or nothing.
workspace_edition() {
  awk '
    /^[[:space:]]*\[/ { section = $0; gsub(/[[:space:]]/, "", section); next }
    section == "[workspace.package]" && /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"[0-9][0-9][0-9][0-9]"/ {
      year = $0; sub(/^[^"]*"/, "", year); sub(/".*$/, "", year)
      print year; exit
    }' "$1"
}

crate_edition() {
  local dir parent found inherit=0
  dir=$(dirname "$1")
  while :; do
    if [[ -f "$dir/Cargo.toml" ]]; then
      if ((inherit == 0)); then
        found=$(package_edition "$dir/Cargo.toml")
        case "$found" in
          [0-9][0-9][0-9][0-9]) printf '%s' "$found"; return 0 ;;
          inherit) inherit=1 ;;
        esac
      fi
      if ((inherit)); then
        found=$(workspace_edition "$dir/Cargo.toml")
        [[ -n "$found" ]] && { printf '%s' "$found"; return 0; }
      fi
    fi
    parent=$(dirname "$dir")
    [[ "$parent" == "$dir" ]] && return 1
    dir=$parent
  done
}
