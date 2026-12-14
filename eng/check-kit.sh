#!/usr/bin/env bash
# Checks the kit (kit/) is well-formed. No network, no toolchain, no jq.
#   bash eng/check-kit.sh
# - every rule, agent and command starts with a YAML header that has a description;
# - every skill folder has a SKILL.md with name and description, and the name matches the folder;
# - every cpp-X command and agent has a rust-X twin, and the reverse;
# - settings.json and hooks.json name only hook scripts that exist, and every hook script parses;
# - backticked .claude/... paths in the kit's markdown point at files that exist;
# - one version: Cargo.toml, the plugin manifest and kit/manifest.json agree;
# - the marketplace file names the plugin and points at its directory;
# - kit/manifest.json lists every kit file (eng/gen-manifest.sh --check);
# - shared reference copies are identical, and no other two skill files are;
# - the old spelling of the product name is gone, and nothing is left over from another edition.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
kit="$repo/kit/.claude"
failures=0
fail() {
  failures=$((failures + 1))
  printf '   x   %s\n' "$1"
}

# header_field <file> <field>: is the field in the leading --- block?
header_field() {
  awk -v f="$2" '
    NR == 1 && $0 != "---" { bad = 1; exit }
    NR > 1 && $0 == "---" { closed = 1; exit }
    index($0, f ":") == 1 { found = 1 }
    END { exit (!bad && closed && found) ? 0 : 1 }
  ' "$1"
}

count() { find "$1" -type f -name "$2" 2>/dev/null | wc -l | tr -d ' '; }

for f in "$kit"/rules/*.md "$kit"/rules/*/*.md "$kit"/agents/*.md "$kit"/commands/*.md; do
  [[ -e "$f" ]] || continue
  header_field "$f" description || fail "${f#"$repo"/}: no YAML header with a description"
done

for d in "$kit"/skills/*/; do
  [[ -d "$d" ]] || continue
  name=$(basename "$d")
  s="${d}SKILL.md"
  if [[ ! -f "$s" ]]; then
    fail "skills/$name: no SKILL.md"
    continue
  fi
  header_field "$s" name || fail "skills/$name/SKILL.md: no name in the header"
  header_field "$s" description || fail "skills/$name/SKILL.md: no description in the header"
  declared=$(awk -F': *' '$1 == "name" { print $2; exit }' "$s" | tr -d '"'"'"' \r')
  [[ "$declared" == "$name" ]] || fail "skills/$name/SKILL.md: name '$declared' does not match the folder"
done

# Mirrored pairs: the two languages offer the same commands and agents.
for d in commands agents; do
  for f in "$kit/$d"/cpp-*.md; do
    [[ -e "$f" ]] || continue
    twin="$kit/$d/rust-${f##*/cpp-}"
    [[ -f "$twin" ]] || fail "$d/${f##*/} has no ${twin##*/}"
  done
  for f in "$kit/$d"/rust-*.md; do
    [[ -e "$f" ]] || continue
    twin="$kit/$d/cpp-${f##*/rust-}"
    [[ -f "$twin" ]] || fail "$d/${f##*/} has no ${twin##*/}"
  done
done

for cfg in "$kit/settings.json" "$kit/hooks/hooks.json"; do
  if [[ ! -f "$cfg" ]]; then
    fail "${cfg#"$repo"/}: missing"
    continue
  fi
  while IFS= read -r script; do
    [[ -f "$kit/hooks/$script" ]] || fail "${cfg#"$repo"/}: names hooks/$script, which does not exist"
  done < <(grep -oE 'hooks/[A-Za-z0-9_.-]+\.sh' "$cfg" | sed 's|^hooks/||' | sort -u)
done

for h in "$kit"/hooks/*.sh "$kit"/hooks/lib/*.sh "$repo"/eng/*.sh; do
  [[ -e "$h" ]] || continue
  bash -n "$h" 2>/dev/null || fail "${h#"$repo"/}: bash syntax error"
done

tick='`'
while IFS= read -r line; do
  file=${line%%:*}
  ref=${line#*:}
  ref=${ref//$tick/}
  case "$ref" in *'<'* | *'*'* | *'{'*) continue ;; esac
  # Files a repo that uses the kit creates; the kit itself does not hold them.
  case "$ref" in .claude/progress.log | .claude/brainiac/kit.lock.json) continue ;; esac
  [[ -e "$repo/kit/$ref" ]] || fail "${file#"$repo"/}: refers to $ref, which is not in the kit"
done < <(grep -roE "$tick"'\.claude/[A-Za-z0-9_./<>*{}-]+'"$tick" "$repo/kit" --include='*.md' --include='*.template' --include='*.mdc' | sort -u)

# One version for the whole product.
json_version() { sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$1" 2>/dev/null | head -1; }
crate_version=$(sed -n '/^\[package\]/,/^\[/s/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$repo/Cargo.toml" | head -1)
[[ -n "$crate_version" ]] || fail "Cargo.toml: no [package] version"
plugin="$kit/.claude-plugin/plugin.json"
if [[ -f "$plugin" ]]; then
  [[ "$(json_version "$plugin")" == "$crate_version" ]] || fail "kit/.claude/.claude-plugin/plugin.json: version '$(json_version "$plugin")' is not Cargo.toml's '$crate_version'"
else
  fail "kit/.claude/.claude-plugin/plugin.json: missing"
fi

# The marketplace entry must name the plugin and point at its directory.
market="$repo/.claude-plugin/marketplace.json"
if [[ -f "$market" ]]; then
  src=$(sed -n 's/.*"source"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$market" | head -1)
  [[ -f "$repo/$src/.claude-plugin/plugin.json" ]] || fail ".claude-plugin/marketplace.json: source '$src' has no .claude-plugin/plugin.json"
  pname=$(sed -n 's/^[[:space:]]*"name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$plugin" 2>/dev/null | head -1)
  grep -q "\"name\"[[:space:]]*:[[:space:]]*\"$pname\"" "$market" || fail ".claude-plugin/marketplace.json: no entry named '$pname'"
else
  fail ".claude-plugin/marketplace.json: missing"
fi

# The manifest lists every kit file, once, with its owner. The generator is the definition.
if [[ -f "$repo/kit/manifest.json" ]]; then
  [[ "$(json_version "$repo/kit/manifest.json")" == "$crate_version" ]] || fail "kit/manifest.json: version is not Cargo.toml's '$crate_version'"
  bash "$repo/eng/gen-manifest.sh" --check >/dev/null 2>&1 || fail "kit/manifest.json is stale: run 'bash eng/gen-manifest.sh' and review the change"
else
  fail "kit/manifest.json: missing (bash eng/gen-manifest.sh writes it)"
fi

# Shared reference copies: a skill must be self-contained, so some reference files exist in more
# than one skill on purpose. eng/shared-copies.txt names them; each group must stay identical,
# and any other identical pair is an accident.
digest() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
declared=$(mktemp)
if [[ -f "$repo/eng/shared-copies.txt" ]]; then
  while IFS= read -r line; do
    case "$line" in '' | '#'*) continue ;; esac
    set -- $line
    name=$1
    shift
    first=""
    for skill in "$@"; do
      f="$kit/skills/$skill/references/$name"
      printf '%s\n' "$f" >>"$declared"
      if [[ ! -f "$f" ]]; then
        fail "eng/shared-copies.txt: skills/$skill/references/$name does not exist"
      elif [[ -z "$first" ]]; then
        first=$f
      else
        cmp -s "$first" "$f" || fail "shared copy differs: skills/$skill/references/$name is not identical to ${first#"$kit"/}"
      fi
    done
  done <"$repo/eng/shared-copies.txt"
else
  fail "eng/shared-copies.txt: missing"
fi
undeclared=$(find "$kit/skills" -type f -size +0c | grep -vxFf "$declared" | while IFS= read -r f; do digest "$f"; done | sort | awk '$1 == prev { print $2 } { prev = $1 }')
rm -f "$declared"
[[ -z "$undeclared" ]] || fail "identical skill files not declared in eng/shared-copies.txt: $(printf '%s' "$undeclared" | sed "s|$kit/||g" | tr '\n' ' ')"

# The product is Brainiac. The kits' old spelling may appear only as another project's real name
# (braniac-dotnet) and in the script that performed the rename.
old_name=$(grep -rnIi 'braniac' "$repo/kit" "$repo/eng" "$repo/.claude-plugin" 2>/dev/null | grep -v -e 'braniac-dotnet' -e 'eng/rename-brand.sh' -e 'eng/check-kit.sh' -e 'eng/audit-sources.py' | cut -d: -f1 | sort -u || true)
[[ -z "$old_name" ]] || fail "old spelling 'braniac' in: $(printf '%s' "$old_name" | sed "s|$repo/||g" | tr '\n' ' ')"

leftovers=$(grep -rnIiE 'dotnet|nuget|csharp|azure|aiden|upstart' "$repo/kit" "$repo/eng" 2>/dev/null | grep -v -e 'dotnet-claude-kit' -e 'eng/check-kit.sh' -e 'eng/rename-brand.sh' -e 'eng/audit-sources.py' -e 'eng/check-docs.sh' | cut -d: -f1 | sort -u || true)
[[ -z "$leftovers" ]] || fail "text from another edition in: $(printf '%s' "$leftovers" | sed "s|$repo/||g" | tr '\n' ' ')"

if ((failures > 0)); then
  echo "   kit check: $failures problem(s)"
  exit 1
fi
echo "   kit check: $(count "$kit/rules" '*.md') rules, $(count "$kit/hooks" '*.sh') hook scripts, $(count "$kit/skills" 'SKILL.md') skills, $(count "$kit/agents" '*.md') agents, $(count "$kit/commands" '*.md') commands OK"
