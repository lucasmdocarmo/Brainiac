#!/usr/bin/env bash
# Rewrites the kits' old spelling (BRANIAC, braniac-cpp, braniac-rust) to Brainiac in a directory.
# Used once, when the two language kits were merged into this repository; kept so the change can
# be read and repeated on a copy of an old kit.
#   bash eng/rename-brand.sh <dir>
# It changes *.md, *.sh, *.json, *.template and *.mdc files, prints each file it changed, and
# never touches the names of two other projects: braniac-dotnet and dotnet-claude-kit.
set -u
dir=${1:?usage: rename-brand.sh <dir>}
[[ -d "$dir" ]] || { echo "not a directory: $dir" >&2; exit 2; }

# The order matters: paths and markers first, then the product names, then what is left.
# braniac-dotnet is parked under a placeholder so no later rule can reach it.
rewrite() {
  sed \
    -e 's/braniac-dotnet/@@KEEP_DOTNET@@/g' \
    -e 's#\.claude/braniac/BRANIAC\.md#.claude/brainiac/BRAINIAC.md#g' \
    -e 's#\.claude/braniac/#.claude/brainiac/#g' \
    -e 's/braniac-cpp:/brainiac:/g' \
    -e 's/braniac-rust:/brainiac:/g' \
    -e 's/braniac-cpp\.mdc/brainiac.mdc/g' \
    -e 's/braniac-rust\.mdc/brainiac.mdc/g' \
    -e 's/braniac-cpp\.json/Cargo.toml/g' \
    -e 's/braniac-rust\.json/Cargo.toml/g' \
    -e 's/\*\*braniac-cpp\*\*, the C++ edition of BRANIAC/**Brainiac**/g' \
    -e 's/\*\*braniac-rust\*\*, the Rust edition of BRANIAC/**Brainiac**/g' \
    -e 's/braniac-cpp/Brainiac/g' \
    -e 's/braniac-rust/Brainiac/g' \
    -e 's/BRANIAC/BRAINIAC/g' \
    -e 's/Braniac/Brainiac/g' \
    -e 's/braniac/brainiac/g' \
    -e 's/@@KEEP_DOTNET@@/braniac-dotnet/g' \
    "$1"
}

while IFS= read -r f; do
  tmp=$(mktemp) || exit 1
  rewrite "$f" >"$tmp"
  if cmp -s "$f" "$tmp"; then
    rm -f "$tmp"
  else
    cat "$tmp" >"$f"
    rm -f "$tmp"
    printf '%s\n' "$f"
  fi
done < <(find "$dir" -type f \( -name '*.md' -o -name '*.sh' -o -name '*.json' -o -name '*.template' -o -name '*.mdc' \) | sort)
