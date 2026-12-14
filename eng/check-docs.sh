#!/usr/bin/env bash
# Checks the documentation against the repository, so a document cannot describe something that
# is not there. Fails (exit 1) when:
#   1. a relative Markdown link points at a file that does not exist;
#   2. a document uses the product's old spelling (history is told once, in docs/roadmap.md);
#   3. a `brainiac <command>` shown in a code block is not a command the CLI has;
#   4. a stated kit count (skills, agents, slash commands, rules, hooks) is not the real count;
#   5. a document under docs/engine, docs/kit or docs/guides lacks its "Who this is for" line or
#      its "Read next" line.
# Evidence is not checked: docs/reviews/, planning/records/ and docs/superpowers/ are records of
# what was true when they were written, and the skills under kit/.claude/skills/ have their own
# check (eng/check-kit.sh). Needs bash, find, grep, sed and awk; no Rust toolchain.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo" || exit 1
problems=0
bad() { printf '   x   %s\n' "$1"; problems=$((problems + 1)); }

docs=()
while IFS= read -r f; do docs+=("$f"); done < <(
  find . -name '*.md' \
    -not -path './target/*' -not -path './.git/*' -not -path './.superpowers/*' \
    -not -path './docs/reviews/*/*' -not -path './planning/records/BRC-*' -not -path './planning/records/M*-CLOSEOUT.md' \
    -not -path './docs/superpowers/*' -not -path './kit/.claude/skills/*' \
    -not -path './tests/*' -not -path './examples/skills/*' | sed 's|^\./||' | LC_ALL=C sort)

# --- 1. relative links -------------------------------------------------------------------------
for f in "${docs[@]}"; do
  dir=$(dirname "$f")
  while IFS= read -r target; do
    case "$target" in '' | http://* | https://* | mailto:* | '#'* | *'{{'* | *'<'*) continue ;; esac
    # Files under kit/repo and kit/templates are copied into another repository: their links
    # are relative to where they land, not to where they are kept.
    case "$f" in kit/repo/* | kit/templates/*) continue ;; esac
    path=${target%%#*}
    [[ -z "$path" ]] && continue
    [[ -e "$dir/$path" ]] || bad "$f: link to $target, which does not exist"
  done < <(awk '/^(```|~~~)/ { fence = !fence; next } !fence' "$f" |
    grep -oE '\]\([^) ]+\)' | sed -E 's/^\]\(//; s/\)$//')
done

# --- 2. the old spelling -----------------------------------------------------------------------
for f in "${docs[@]}"; do
  case "$f" in CHANGELOG.md | THIRD-PARTY-NOTICES.md | docs/roadmap.md | docs/consolidation-audit.md | docs/engine/review-2026-12.md) continue ;; esac
  if hit=$(sed 's/braniac-dotnet//g; s/braniac-ai//g' "$f" | grep -inE 'braniac' | head -1); then
    [[ -n "$hit" ]] && bad "$f: old spelling: $(printf '%s' "$hit" | cut -c1-100)"
  fi
done

# --- 3. CLI commands shown in code blocks ------------------------------------------------------
# The list the CLI prints for `brainiac --json`, read from the source so no build is needed.
commands=$(grep -oE '"commands":\[[^]]*\]' src/lib.rs src/cli.rs 2>/dev/null | head -1 |
  sed -E 's/^[^[]*\[//; s/\]$//' | tr ',' '\n' | sed -E 's/^"//; s/"$//')
if [[ -z "$commands" ]]; then
  bad "eng/check-docs.sh: could not read the command list from src/lib.rs"
else
  for f in "${docs[@]}"; do
    while IFS= read -r line; do
      # words after the program name, up to the first option, file name or redirection
      words=$(printf '%s\n' "$line" | sed -E 's/^.*brainiac[[:space:]]+//' | awk '{
        out = ""
        for (i = 1; i <= NF && i <= 2; i++) {
          if ($i !~ /^[a-z][a-z-]*$/) break
          out = out (out == "" ? "" : " ") $i
        }
        print out }')
      [[ -z "$words" ]] && continue
      first=${words%% *}
      if printf '%s\n' "$commands" | grep -qxF -- "$words"; then continue; fi
      if printf '%s\n' "$commands" | grep -qxF -- "$first"; then continue; fi
      # `brainiac workflow status|next` style lines name several commands at once: accept a known group
      if [[ "$line" == *'|'* ]] && printf '%s\n' "$commands" | grep -q -- "^$first "; then continue; fi
      bad "$f: shows 'brainiac $words', which is not a command of the CLI"
    # A command shown together with the CLI's own "Invalid arguments" answer is an example of a
    # refusal, so it is not held against the command list.
    done < <(awk '
      /^(```|~~~)/ { if (held != "") print held; held = ""; fence = !fence; next }
      !fence { next }
      /^Invalid arguments\./ || /"error":"invalid_arguments"/ { held = ""; next }
      { if (held != "") print held; held = $0 }
      END { if (held != "") print held }' "$f" |
      grep -E '(^|[[:space:]/$])brainiac[[:space:]]+[a-z]' | grep -vE '^[[:space:]]*#|brainiac kit ')
  done
fi

# --- 4. stated kit counts ----------------------------------------------------------------------
k=kit/.claude
n_skills=$(find $k/skills -mindepth 2 -maxdepth 2 -name SKILL.md | wc -l | tr -d ' ')
n_rust_skills=$(find $k/skills -mindepth 2 -maxdepth 2 -name SKILL.md | grep -cE '/(rust-[^/]*|[^/]*-rust(-[^/]*)?)/SKILL.md$')
n_cpp_skills=$((n_skills - n_rust_skills))
n_agents=$(find $k/agents -name '*.md' | wc -l | tr -d ' ')
n_commands=$(find $k/commands -name '*.md' | wc -l | tr -d ' ')
n_rules=$(find $k/rules -name '*.md' | wc -l | tr -d ' ')
n_hooks=$(find $k/hooks -maxdepth 1 -name '*.sh' | wc -l | tr -d ' ')
check_count() { # <file> <noun regex> <allowed numbers, space separated>
  local f=$1 noun=$2 allowed=" $3 " n
  while IFS= read -r n; do
    [[ "$allowed" == *" $n "* ]] || bad "$f: says '$n ${noun%%|*}' but the kit has:$allowed"
  done < <(grep -oE "\b[0-9]+ ($noun)\b" "$f" | awk '{ print $1 }' | sort -u)
}
for f in "${docs[@]}"; do
  case "$f" in CHANGELOG.md | docs/roadmap.md | docs/consolidation-audit.md) continue ;; esac
  check_count "$f" 'skills' "$n_skills $n_cpp_skills $n_rust_skills"
  check_count "$f" 'agents' "$n_agents $((n_agents / 2))"
  check_count "$f" 'slash commands' "$n_commands $((n_commands / 2))"
  check_count "$f" 'hooks' "$n_hooks 3 4"
  check_count "$f" 'rules' "$n_rules 4 $(find $k/rules/cpp -name '*.md' | wc -l | tr -d ' ') $(find $k/rules/rust -name '*.md' | wc -l | tr -d ' ')"
done

# --- 5. the teaching frame ---------------------------------------------------------------------
for f in "${docs[@]}"; do
  case "$f" in docs/engine/review-2026-12.md) continue ;; docs/engine/* | docs/kit/* | docs/guides/*) ;; *) continue ;; esac
  grep -q '^\*\*Who this is for:\*\*' "$f" || bad "$f: no '**Who this is for:**' line"
  grep -q '^\*\*Read next:\*\*' "$f" || bad "$f: no '**Read next:**' line"
done

if ((problems)); then
  printf '   docs check: %d problem(s)\n' "$problems"
  exit 1
fi
printf '   docs check: %d documents, links, command names and kit counts OK\n' "${#docs[@]}"
