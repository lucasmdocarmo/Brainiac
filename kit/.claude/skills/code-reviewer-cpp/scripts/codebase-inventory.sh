#!/usr/bin/env bash
# codebase-inventory.sh — mechanical first pass for a C++ code review.
#
# Usage: ./codebase-inventory.sh [repo_root] [--include-vendor]
#
# Prints file/line counts, the largest files, smell-density counts (raw
# new/delete vs. make_unique/make_shared, using-namespace-in-header, TODO
# markers, catch(...) occurrences), counts of constructs that matter on a
# hot path (see references/hot-path-review.md), the most-included headers,
# and a check for missing review infrastructure (compile_commands.json,
# .clang-tidy, a tests directory). The two arguments may come in either
# order. This is a heuristic scan meant to point the manual reading pass at
# the highest-risk files first — it is not a substitute for reading the
# code. Requires GNU find/grep/xargs (standard on Linux; Git Bash and MSYS2
# on Windows have them, macOS needs the GNU versions).
#
# It only reads files: it runs no git command, installs nothing and writes
# nothing. The .git directory is skipped, not queried.

set -uo pipefail

ROOT="."
INCLUDE_VENDOR=0
for arg in "$@"; do
  case "$arg" in
    --include-vendor) INCLUDE_VENDOR=1 ;;
    *) ROOT="$arg" ;;
  esac
done

if [ ! -d "$ROOT" ]; then
  echo "error: '$ROOT' is not a directory" >&2
  exit 1
fi

cd "$ROOT" || exit 1

PRUNE=(-path '*/.git' -o -path '*/build' -o -path '*/cmake-build-*' -o -path '*/node_modules')
if [ "$INCLUDE_VENDOR" -eq 0 ]; then
  PRUNE+=(-o -path '*/third_party' -o -path '*/vendor' -o -path '*/external')
fi

# Headers, sources, and the common extensions for inline/template
# implementation files (.inl .ipp .tpp) and module interface units (.ixx .cppm).
HDR_EXT_REGEX='\.(h|hpp|hh|hxx|h\+\+|inl|ipp|tpp)$'
ALL_EXT_REGEX='\.(cpp|cc|cxx|c\+\+|C|ixx|cppm|h|hpp|hh|hxx|h\+\+|inl|ipp|tpp)$'

find_src() {
  find . -regextype posix-extended \( "${PRUNE[@]}" \) -prune -o -type f -regex ".*$1" -print
}

echo "== Code Reviewer C++: codebase inventory =="
echo "Root: $(pwd)"
[ "$INCLUDE_VENDOR" -eq 0 ] && echo "(third_party/vendor/external excluded — pass --include-vendor to include them)"
echo

# One path per line; xargs -d '\n' keeps paths with spaces intact, -r runs
# nothing when there is no input, and grep . drops an empty line.
xa() { grep . | xargs -r -d '\n' "$@"; }

FILES=$(find_src "$ALL_EXT_REGEX")
FILE_COUNT=$(printf '%s\n' "$FILES" | grep -c . || true)
if [ "$FILE_COUNT" -eq 0 ]; then
  echo "No C/C++ source or header files found under $(pwd)."
  exit 0
fi

# count_matches <extended regex>: occurrences in all files (comments and strings included).
count_matches() { printf '%s\n' "$FILES" | xa grep -Eoh -e "$1" 2>/dev/null | wc -l | tr -d ' '; }

TOTAL_LOC=$(printf '%s\n' "$FILES" | xa wc -l 2>/dev/null | grep -v ' total$' | awk '{sum+=$1} END{print sum+0}')

echo "-- Size --"
echo "C/C++ source+header files: $FILE_COUNT"
echo "Total lines: $TOTAL_LOC"
echo

echo "-- Largest files (candidate God-files, top 15) --"
printf '%s\n' "$FILES" | xa wc -l 2>/dev/null | grep -v ' total$' | sort -rn | head -15
echo

echo "-- Raw new/delete density (heuristic; does not exclude comments/strings) --"
NEW_COUNT=$(count_matches '\bnew\b')
DELETE_COUNT=$(count_matches '\bdelete\b')
SMART_COUNT=$(count_matches '\bmake_(unique|shared)\b')
echo "new: $NEW_COUNT   delete: $DELETE_COUNT   make_unique/make_shared: $SMART_COUNT"
echo "(the delete count includes '= delete' declarations and 'delete[]'; a large new/delete count"
echo " relative to make_unique/make_shared is worth reading into first)"
echo

echo "-- 'using namespace' in headers --"
HEADERS=$(find_src "$HDR_EXT_REGEX")
printf '%s\n' "$HEADERS" | xa grep -Hn 'using namespace' 2>/dev/null | head -20
echo

echo "-- TODO/FIXME/HACK/XXX markers --"
printf '%s\n' "$FILES" | xa grep -Eoh 'TODO|FIXME|HACK|XXX' 2>/dev/null | sort | uniq -c | sort -rn
echo

echo "-- catch (...) occurrences (verify by hand whether the body is empty) --"
printf '%s\n' "$FILES" | xa grep -Hn 'catch[[:space:]]*([[:space:]]*\.\.\.[[:space:]]*)' 2>/dev/null | head -20
echo

echo "-- Hot-path construct counts (where to read first, not findings; see references/hot-path-review.md) --"
echo "std::function:                     $(count_matches '\bstd::function\b')"
echo "shared_ptr / make_shared:          $(count_matches '\b(shared_ptr|make_shared)\b')"
echo "node-based containers (std::map, set, list; unordered_ and multi forms included):"
echo "                                   $(count_matches '\bstd::(unordered_)?(multi)?(map|set)\b|\bstd::(forward_)?list\b')"
echo "virtual:                           $(count_matches '\bvirtual\b')"
echo "std::endl:                         $(count_matches '\bstd::endl\b')"
echo "mutex types:                       $(count_matches '\bstd::(recursive_|timed_|recursive_timed_|shared_|shared_timed_)?mutex\b')"
echo "std::atomic:                       $(count_matches '\bstd::atomic')"
echo "memory_order_relaxed / ::relaxed:  $(count_matches '\bmemory_order(_|::)relaxed\b')"
echo

echo "-- Most-included headers (top 20; approximates build-time hotspots) --"
printf '%s\n' "$FILES" | xa grep -hoE '#include[[:space:]]*["<][^">]+[">]' 2>/dev/null \
  | sort | uniq -c | sort -rn | head -20
echo

echo "-- Review infrastructure check --"
CDB_FOUND=$(find . -maxdepth 3 -name compile_commands.json -not -path '*/.git/*' 2>/dev/null | head -1)
if [ -n "$CDB_FOUND" ]; then
  echo "compile_commands.json: present ($CDB_FOUND)"
else
  echo "compile_commands.json: none in the top 3 levels (needed by run-static-analysis.sh; CMake writes it"
  echo "  into the build directory with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON, Ninja and Makefile generators only)"
fi
if [ -f .clang-tidy ]; then
  echo ".clang-tidy: present"
else
  echo ".clang-tidy: MISSING (see assets/clang-tidy-starter.clang-tidy)"
fi
if [ -f CMakeLists.txt ] || [ -f conanfile.txt ] || [ -f conanfile.py ] || [ -f vcpkg.json ]; then
  echo "build/dependency manifest: present at root"
else
  echo "build/dependency manifest: none found at root (check subdirectories manually)"
fi
if find . -maxdepth 3 -type d \( -iname 'test' -o -iname 'tests' -o -iname 'unittests' \) 2>/dev/null | grep -q .; then
  echo "tests directory: found"
else
  echo "tests directory: none found in the top 3 levels — confirm manually before flagging"
fi
echo
echo "== Inventory complete — use this to prioritize the manual reading pass in code-smell-catalog.md =="
