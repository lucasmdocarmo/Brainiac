#!/usr/bin/env bash
# Copies the Brainiac kit into a repository, for C++, for Rust or for both.
#
#   bash eng/install-kit.sh --project DIR --lang cpp|rust|both [--dry-run]
#
# What it does, in DIR:
#   .claude/                  the kit's shared files and the chosen language's files (kit/manifest.json
#                             says which file belongs to which); the plugin-only files are left out
#   .claude/brainiac/kit.lock.json   the kit version and the languages chosen; the hooks read it
#   AGENTS.md                 created, or given the BRAINIAC section between its two markers; text
#                             outside the markers is never touched
#   CLAUDE.md                 created when there is none
#   .github/copilot-instructions.md, .cursor/rules/brainiac.mdc     created when there are none
#
# It never replaces a file that is already there and differs: it keeps yours and says so. Running
# it again changes nothing. It runs no git command and writes nowhere outside DIR.
# Exit status: 0 done, 2 wrong usage or a project it will not write to.
set -u
shopt -u patsub_replacement 2>/dev/null || true # bash 5.2: keep & literal in ${var//pattern/text}

repo=$(cd "$(dirname "$0")/.." && pwd -P)
kit="$repo/kit"
manifest="$kit/manifest.json"

usage() {
  echo "usage: bash eng/install-kit.sh --project DIR --lang cpp|rust|both [--dry-run]" >&2
  exit 2
}
die() {
  echo "install-kit: $1" >&2
  exit 2
}

project=""
lang=""
dry=0
while (($#)); do
  case $1 in
    --project) [[ $# -ge 2 ]] || usage; project=$2; shift 2 ;;
    --lang) [[ $# -ge 2 ]] || usage; lang=$2; shift 2 ;;
    --dry-run) dry=1; shift ;;
    *) usage ;;
  esac
done
[[ -n "$project" && -n "$lang" ]] || usage
case $lang in
  cpp) langs="cpp"; lang_name="C++"; lock_langs='"cpp"' ;;
  rust) langs="rust"; lang_name="Rust"; lock_langs='"rust"' ;;
  both) langs="cpp rust"; lang_name="C++ and Rust"; lock_langs='"cpp", "rust"' ;;
  *) die "--lang must be cpp, rust or both, not '$lang'" ;;
esac
[[ -d "$project" ]] || die "'$project' is not a directory"
project=$(cd "$project" && pwd -P)
[[ "$project" == "$repo" || -f "$project/kit/manifest.json" ]] &&
  die "'$project' is the Brainiac repository itself; give the repository that will use the kit"
[[ -f "$manifest" ]] || die "kit/manifest.json is missing; run bash eng/gen-manifest.sh"
version=$(sed -n 's/^  "version": "\([^"]*\)".*/\1/p' "$manifest" | head -1)

copied=0
same=0
kept=0
kept_list=""

# place <source file> <path relative to the project>
place() {
  local src=$1 rel=$2 dst="$project/$2"
  if [[ -e "$dst" ]]; then
    if cmp -s "$src" "$dst"; then
      same=$((same + 1))
    else
      kept=$((kept + 1))
      kept_list="$kept_list   kept (yours differs from the kit's): $rel"$'\n'
    fi
    return
  fi
  copied=$((copied + 1))
  ((dry)) && return
  mkdir -p "$(dirname "$dst")" && cp -p "$src" "$dst"
}

# write_file <path relative to the project> <content>: same counting as place, for generated files
write_file() {
  local rel=$1 content=$2 dst="$project/$1"
  if [[ -e "$dst" ]]; then
    if [[ "$(cat "$dst")" == "$content" ]]; then same=$((same + 1)); return 1; fi
    return 2
  fi
  copied=$((copied + 1))
  ((dry)) && return 0
  mkdir -p "$(dirname "$dst")" && printf '%s\n' "$content" >"$dst"
}

wanted() { # <owner>
  [[ $1 == core ]] && return 0
  local l
  for l in $langs; do [[ $1 == "$l" ]] && return 0; done
  return 1
}

# --- the kit's files -----------------------------------------------------------------------------
while IFS='|' read -r path owner; do
  wanted "$owner" || continue
  case $path in
    .claude/.claude-plugin/* | .claude/hooks/hooks.json) continue ;; # used only when loaded as a plugin
    .claude/*) place "$kit/$path" "$path" ;;
    repo/*) place "$kit/$path" "${path#repo/}" ;;
  esac
done < <(sed -n 's/^    { "path": "\([^"]*\)", "owner": "\([^"]*\)".*/\1|\2/p' "$manifest")

# --- the lock ------------------------------------------------------------------------------------
lock=$(printf '{\n  "schema": "brainiac-kit-lock/v1",\n  "version": "%s",\n  "languages": [%s]\n}' "$version" "$lock_langs")
lock_rel=.claude/brainiac/kit.lock.json
write_file "$lock_rel" "$lock"
if [[ $? -eq 2 ]]; then # an older lock: the languages or the version changed
  copied=$((copied + 1))
  ((dry)) || printf '%s\n' "$lock" >"$project/$lock_rel"
fi

# --- AGENTS.md and CLAUDE.md ---------------------------------------------------------------------
read_file() { cat "$kit/templates/$1"; }
join_lang() { # <file name>: the file of each chosen language, joined
  local l out=""
  for l in $langs; do out="${out:+$out$'\n'}$(read_file "$l/$1")"; done
  printf '%s' "$out"
}
lang_files=""
lang_imports=""
for l in $langs; do
  lang_files="${lang_files:+$lang_files and }\`.claude/brainiac/$l.md\`"
  lang_imports="${lang_imports:+$lang_imports$'\n'}@.claude/brainiac/$l.md"
done
name=$(basename "$project")

section=$(read_file AGENTS.section.md.template)
section=${section//\{\{LANGUAGE\}\}/$lang_name}
section=${section//\{\{LANGUAGE_FILES\}\}/$lang_files}
section=${section//\{\{VERIFY\}\}/$(join_lang verify.md)}

agents_note=""
if [[ ! -e "$project/AGENTS.md" ]]; then
  agents=$(read_file AGENTS.md.template)
  agents=${agents//\{\{NAME\}\}/$name}
  agents=${agents//\{\{BRAINIAC\}\}/$section}
  write_file AGENTS.md "$agents"
else
  if grep -q '^<!-- brainiac:begin' "$project/AGENTS.md"; then
    # The section travels in the environment: BSD awk refuses a -v value that holds a newline.
    new=$(SECTION="$section" awk '
      /^<!-- brainiac:begin/ { print ENVIRON["SECTION"]; skipping = 1; next }
      /^<!-- brainiac:end -->/ { skipping = 0; next }
      !skipping' "$project/AGENTS.md")
    agents_note="replaced the BRAINIAC section of AGENTS.md"
  else
    new="$(cat "$project/AGENTS.md")"$'\n\n'"$section"
    agents_note="added the BRAINIAC section at the end of AGENTS.md"
  fi
  if [[ "$new" == "$(cat "$project/AGENTS.md")" ]]; then
    same=$((same + 1))
    agents_note=""
  else
    copied=$((copied + 1))
    ((dry)) || printf '%s\n' "$new" >"$project/AGENTS.md"
  fi
fi

claude_note=""
if [[ ! -e "$project/CLAUDE.md" ]]; then
  claude=$(read_file CLAUDE.md.template)
  commands=$(join_lang commands.md)
  claude=${claude//\{\{NAME\}\}/$name}
  claude=${claude//\{\{LANGUAGE\}\}/$lang_name}
  claude=${claude//\{\{STACK\}\}/<the language standard or edition, the build system, the main libraries>}
  claude=${claude//\{\{LANGUAGE_IMPORTS\}\}/$lang_imports}
  claude=${claude//\{\{COMMANDS\}\}/${commands//\{\{PRESET\}\}/<preset>}}
  claude=${claude//\{\{RUN\}\}/# <how to run the program>}
  claude=${claude//\{\{LAYOUT\}\}/<the top-level folders and what each holds>}
  claude=${claude//\{\{NOTES_HINT\}\}/$(join_lang notes-hint.md)}
  claude=${claude//\{\{REVIEW_HINT\}\}/$(join_lang review-hint.md)}
  write_file CLAUDE.md "$claude"
else
  missing=""
  for line in "@AGENTS.md" "@.claude/brainiac/BRAINIAC.md" $lang_imports; do
    grep -qxF -- "$line" "$project/CLAUDE.md" || missing="$missing     $line"$'\n'
  done
  [[ -z "$missing" ]] && same=$((same + 1))
  [[ -n "$missing" ]] && claude_note="CLAUDE.md is yours and was not changed. Add these lines to it so Claude Code loads the kit:"$'\n'"$missing"
fi

# --- report --------------------------------------------------------------------------------------
verb="copied"
((dry)) && verb="would copy"
printf 'Brainiac kit %s for %s -> %s\n' "$version" "$lang_name" "$project"
if ((dry)); then
  printf '   would copy %d files, %d are already the same, %d of yours differ and would be kept\n' "$copied" "$same" "$kept"
else
  printf '   %d copied, %d already the same, %d kept\n' "$copied" "$same" "$kept"
fi
[[ -n "$kept_list" ]] && printf '%s' "$kept_list"
if [[ "$kept_list" == *".claude/settings.json"* ]]; then
  printf '   Your .claude/settings.json was kept, so the kit'"'"'s hooks are not wired yet: merge the\n'
  printf '   "permissions" and "hooks" entries of %s into it.\n' "$kit/.claude/settings.json"
fi
[[ -n "$agents_note" ]] && printf '   %s%s\n' "$( ((dry)) && printf 'would have ')" "$agents_note"
[[ -n "$claude_note" ]] && printf '   %s' "$claude_note"
exit 0
