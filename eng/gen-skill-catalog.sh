#!/usr/bin/env bash
# Writes docs/kit/skills.md: the catalog of the kit's skills, built from each SKILL.md header so
# the catalog cannot say something the skills do not.
#   bash eng/gen-skill-catalog.sh           write docs/kit/skills.md
#   bash eng/gen-skill-catalog.sh --check   exit 1 when the file on disk differs
# A skill's area comes from the table in area_of below; a skill that is not in it lands under
# "Not yet placed", which is the reminder to place it.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
skills="$repo/kit/.claude/skills"
out="$repo/docs/kit/skills.md"

area_of() {
  case $1 in
    cpp-standards | cpp-coding-standards | cpp-modern-idioms | cpp-stl | cpp-templates-generic-programming) echo "1 The language and its library" ;;
    rust-idioms | rust-design-patterns-std) echo "1 The language and its library" ;;
    cpp-build-tooling | cpp-testing | cpp-debugging | cpp-compilers-codegen) echo "2 Building, testing, debugging" ;;
    rust-compiler-codegen-build | rust-debugging-profiling-observability) echo "2 Building, testing, debugging" ;;
    low-latency-hpc-engineering | cpp-memory-allocators | cpp-lock-free-concurrency | cpp-low-latency-networking | cpp-computer-architecture | cpp-profiling-observability | cpp-os-kernel-tuning) echo "3 Performance and low latency" ;;
    rust-memory-allocators | rust-lock-free-concurrency | rust-async-io-networking) echo "3 Performance and low latency" ;;
    cpp-embedded-baremetal | cpp-data-messaging | cpp-security-hardening) echo "4 Systems, data and security" ;;
    rust-unsafe-ffi-security | rust-embedded-os-systems | rust-data-messaging) echo "4 Systems, data and security" ;;
    advanced-cpp-engineering | cpp-design-architecture | code-reviewer-cpp | principal-dsa-cpp) echo "5 Design and review" ;;
    advanced-rust-engineering | rust-code-review) echo "5 Design and review" ;;
    *) echo "9 Not yet placed" ;;
  esac
}
lang_of() { case $1 in rust-* | *-rust | *-rust-*) echo rust ;; *) echo cpp ;; esac; }

# The description from the header, on one line: a plain `description: text`, or a folded block.
description_of() {
  awk '
    NR == 1 && /^---$/ { inhead = 1; next }
    inhead && /^---$/ { exit }
    inhead && /^description:/ {
      sub(/^description:[[:space:]]*/, ""); got = 1
      if ($0 !~ /^[>|][-+]?$/) printf "%s", $0
      next
    }
    inhead && got && /^[[:space:]]+[^[:space:]]/ { sub(/^[[:space:]]+/, ""); printf " %s", $0; next }
    inhead && got { exit }' "$1" | sed -E 's/^ //; s/^"//; s/"$//'
}
# What the skill covers: the description up to its first " - " or its first sentence end.
summary_of() { printf '%s' "$1" | sed -E 's/ - .*$//; s/\. .*$//; s/[.:]$//; s/\|/\\|/g'; }

rows() { # <lang>: "area|name|summary|files" lines, sorted by area then name
  local d name
  for d in "$skills"/*/; do
    name=$(basename "$d")
    [[ $(lang_of "$name") == "$1" ]] || continue
    printf '%s|%s|%s|%s\n' "$(area_of "$name")" "$name" "$(summary_of "$(description_of "$d/SKILL.md")")" \
      "$(find "$d" -type f -name '*.md' ! -name NOTICE.md | wc -l | tr -d ' ')"
  done | LC_ALL=C sort
}
table() { # <lang>
  local area="" a name summary files
  while IFS='|' read -r a name summary files; do
    if [[ "$a" != "$area" ]]; then
      area=$a
      printf '\n### %s\n\n| Skill | What it covers | Files |\n|---|---|---|\n' "${a#* }"
    fi
    printf '| [`%s`](../../kit/.claude/skills/%s/SKILL.md) | %s | %s |\n' "$name" "$name" "$summary" "$files"
  done < <(rows "$1")
}
count() { rows "$1" | wc -l | tr -d ' '; }

generate() {
  local n_cpp n_rust
  n_cpp=$(count cpp)
  n_rust=$(count rust)
  cat <<HEAD
# The skill catalog

**Who this is for:** anyone choosing which skill to read for a task, and anyone checking what the
kit knows about a subject.

A *skill* is a folder of Markdown that a coding agent reads before it works on a subject: one
\`SKILL.md\` that says when to use it and gives the core rules, and a \`references/\` folder with
the depth (the agent opens a reference only when the task needs it, which keeps its context
small). The kit has $((n_cpp + n_rust)) skills: $n_cpp for C++ and $n_rust for Rust.

This page is generated from the skills' own headers by \`bash eng/gen-skill-catalog.sh\`; do not
edit it by hand. "What it covers" is the opening of the skill's description; the full description,
which also says when to use the skill, is at the top of its \`SKILL.md\`. "Files" counts the
skill's Markdown files.

## How to use a skill

- **In Claude Code** you do not call a skill. Claude reads the descriptions and loads the skill
  that fits the task; the kit's slash commands (\`/cpp-review\`, \`/rust-optimize\`, ...) name the
  skills they need. You can also say "use the cpp-stl skill".
- **In Codex, Copilot or Cursor** the agent is told by \`AGENTS.md\` to read
  \`.claude/skills/<name>/SKILL.md\` before working on a matching task.
- **As a person**, open the \`SKILL.md\` and follow its links into \`references/\`.

Every statement in a skill was checked against a primary source and its examples were compiled;
the check logs are in [\`docs/reviews/\`](../reviews/README.md).

## C++ ($n_cpp skills)
HEAD
  table cpp
  printf '\n## Rust (%s skills)\n' "$n_rust"
  table rust
  cat <<'TAIL'

## Shared reference files

Three C++ skills (`advanced-cpp-engineering`, `code-reviewer-cpp`, `low-latency-hpc-engineering`)
each carry a copy of the same nine reference files, because a skill must be readable on its own.
The copies are kept identical by `eng/check-kit.sh`, which reads the list from
`eng/shared-copies.txt`: change one copy and the check fails until the others match.

**Read next:** [how skills are written and verified](authoring.md), and
[the kit overview](overview.md).
TAIL
}

if [[ "${1:-}" == --check ]]; then
  [[ -f "$out" ]] || { echo "gen-skill-catalog: docs/kit/skills.md is missing" >&2; exit 1; }
  if generate | cmp -s - "$out"; then exit 0; fi
  echo "gen-skill-catalog: docs/kit/skills.md is stale; run bash eng/gen-skill-catalog.sh" >&2
  exit 1
fi
mkdir -p "$(dirname "$out")"
generate >"$out"
echo "   wrote docs/kit/skills.md"
