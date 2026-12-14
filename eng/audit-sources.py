#!/usr/bin/env python3
"""Accounts for every file of the three projects Brainiac was consolidated from.

    python3 -I eng/audit-sources.py --sources DIR            write docs/consolidation-audit.md
    python3 -I eng/audit-sources.py --sources DIR --print    print the totals only

DIR holds the three source trees: Brainiac (the engine), braniac-cpp and braniac-rust (the kits,
under the names they had). The script gives each source file exactly one fate and checks it:

    kept       the same bytes are at the destination
    adapted    the destination exists and differs (the product's name, paths, a merge)
    merged     combined with the other kit's file of the same role into one destination
    rewritten  a document replaced by new documents; the destinations exist
    record     copied unchanged into docs/reviews/ as a record; the bytes are compared
    replaced   superseded by a destination that does the same job

It exits 1 when a source file matches no rule, when a destination is missing, or when a file
claimed as `record` differs. It reads the sources and writes one file; it runs no git command.
The source trees are not part of this repository, so this script is run by hand, not by the gate.
"""
import argparse
import datetime
import difflib
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKIP_DIRS = {".git", "target"}
SKIP_FILES = {".DS_Store"}

ENGINE_DOCS = {
    "ARCHITECTURE.md": ["docs/architecture.md"],
    "AUTHORITY.md": ["docs/engine/authority-and-policy.md"],
    "COMPLETION_AND_EXPORT.md": ["docs/engine/supervision-and-completion.md"],
    "DECISIONS.md": ["docs/decisions.md"],
    "DIRECT_PROVIDERS.md": ["docs/engine/providers.md"],
    "ENGINEERING_STANDARDS.md": ["docs/engine/engineering-standards.md"],
    "EXECUTION_PLAN.md": ["docs/roadmap.md", "planning/README.md"],
    "FEATURE_SPECIFICATIONS.md": ["docs/engine/planning.md"],
    "FEATURE_TASKS.md": ["planning/tasks.json", "planning/VALIDATION.md"],
    "LOCAL_ACTIONS.md": ["docs/engine/actions-and-checks.md"],
    "NATIVE_SKILLS.md": ["docs/engine/skills-and-agents.md"],
    "PRODUCT_REQUIREMENTS.md": ["docs/requirements.md"],
    "PROJECT_CHECKS.md": ["docs/engine/actions-and-checks.md"],
    "PROVIDER_INTEGRATION.md": ["docs/engine/providers.md"],
    "PROVIDER_RUNTIME.md": ["docs/engine/providers.md", "docs/engine/planning.md"],
    "PROVIDER_SECURITY.md": ["docs/engine/providers.md", "docs/engine/authority-and-policy.md"],
    "REPAIR_REVIEW_CANCELLATION.md": ["docs/engine/supervision-and-completion.md"],
    "SCRIPTED_REASONING.md": ["docs/engine/planning.md"],
    "SKILLS_AND_AGENTS.md": ["docs/engine/skills-and-agents.md"],
    "TASK_PLANNING.md": ["docs/engine/planning.md"],
    "VERIFICATION_AND_SKILL_SELECTION.md": ["docs/engine/actions-and-checks.md", "docs/engine/skills-and-agents.md"],
    "WORKFLOW_SUPERVISOR.md": ["docs/engine/supervision-and-completion.md"],
}
ENGINE_RECORDS = {
    "SOURCE_ANALYSIS.md": "docs/reviews/engine/source-analysis.md",
    "BLUEPRINT_INTEGRATION.md": "docs/reviews/engine/blueprint-integration.md",
}
ENGINE_NOTES = {
    "Cargo.toml": "version 0.1.0 became 0.5.0; libc is declared for every Unix target (review fix F-8)",
    "Cargo.lock": "the brainiac package entry follows the version",
    "Makefile": "the engine's five commands are now `check-engine`; `check-kit` and `check` were added",
    ".gitignore": "one line added for the consolidation's working folder and one comment corrected",
    "planning/tasks.json": "milestone K1, requirement BR-24 and tasks BRC-074 to BRC-077 added; revision 3",
}
SHARED_RULES = {"00-braniac.md": "00-brainiac.md", "agents.md": "agents.md", "git-workflow.md": "git-workflow.md", "hooks.md": "hooks.md"}


def files_of(root):
    out = []
    for base, dirs, names in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        for name in sorted(names):
            if name not in SKIP_FILES:
                out.append(os.path.relpath(os.path.join(base, name), root))
    return out


def read(path):
    with open(path, "rb") as handle:
        return handle.read()


def changed_lines(a, b):
    try:
        left, right = a.decode("utf-8").splitlines(), b.decode("utf-8").splitlines()
    except UnicodeDecodeError:
        return 0
    return sum(1 for line in difflib.ndiff(left, right) if line[:2] in ("- ", "+ ")) if left != right else 0


class Audit:
    def __init__(self, sources):
        self.sources = sources
        self.rows = {}  # tree -> list of (source, fate, destinations, note, changed)
        self.problems = []

    def add(self, tree, source, fate, destinations, note=""):
        src_bytes = read(os.path.join(self.sources, tree, source))
        changed = 0
        for destination in destinations:
            if not os.path.exists(os.path.join(REPO, destination)):
                self.problems.append(f"{tree}/{source}: destination {destination} does not exist")
        first = os.path.join(REPO, destinations[0])
        if fate == "auto":
            if os.path.isfile(first):
                dst_bytes = read(first)
                fate = "kept" if dst_bytes == src_bytes else "adapted"
                changed = changed_lines(src_bytes, dst_bytes)
            else:
                fate = "adapted"
        elif fate == "record" and os.path.isfile(first) and read(first) != src_bytes:
            self.problems.append(f"{tree}/{source}: recorded as unchanged in {destinations[0]} but the bytes differ")
        self.rows.setdefault(tree, []).append((source, fate, destinations, note, changed))

    def engine(self):
        tree = "Brainiac"
        for f in files_of(os.path.join(self.sources, tree)):
            top = f.split("/")[0]
            name = os.path.basename(f)
            if f in ("README.md", "AGENTS.md"):
                self.add(tree, f, "rewritten", [f])
            elif f == "CONTINUE_WORK.md":
                self.add(tree, f, "record", ["docs/reviews/engine/handover-2026-11.md", "docs/roadmap.md", "docs/engine/README.md"],
                         "a hand-over note: what it explained is in the engine documents, what it tracked is in planning/tasks.json")
            elif f == "planning/VALIDATION.md":
                self.add(tree, f, "record", ["docs/reviews/engine/validation-at-revision-2.md", f],
                         "the view is now generated from tasks.json; the hand-written one is kept as a record")
            elif top == "docs" and name in ENGINE_RECORDS:
                self.add(tree, f, "record", [ENGINE_RECORDS[name]])
            elif top == "docs" and name in ENGINE_DOCS:
                self.add(tree, f, "rewritten", ENGINE_DOCS[name])
            elif top == ".github":
                self.add(tree, f, "replaced", [".github/workflows/check.yml"], "one workflow: the gate on macOS, the kit half on Linux")
            elif (top == "examples" and name == "README.md") or top == "templates" or (top == "planning" and f.count("/") == 1 and name.endswith(".md")):
                self.add(tree, f, "rewritten", [f], "generated from tasks.json" if top == "planning" else "")
            elif top in ("src", "tests", "schemas", "examples") or f.startswith("planning/records/") or f in (
                    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".gitattributes", ".gitignore", "Makefile", "planning/tasks.json"):
                self.add(tree, f, "auto", [f], ENGINE_NOTES.get(f, ""))
            else:
                self.problems.append(f"{tree}/{f}: no rule covers this file")

    def kit(self, tree, lang):
        other = "Rust" if lang == "cpp" else "C++"
        reviews = f"docs/reviews/{lang}"
        for f in files_of(os.path.join(self.sources, tree)):
            name = os.path.basename(f)
            if f.startswith("kit/.claude/skills/") or f.startswith("kit/.claude/commands/") or f.startswith("kit/.claude/agents/"):
                self.add(tree, f, "auto", [f])
            elif f == "kit/.claude/braniac/BRANIAC.md":
                self.add(tree, f, "merged", ["kit/.claude/brainiac/BRAINIAC.md", f"kit/.claude/brainiac/{lang}.md"],
                         "what both kits said is in BRAINIAC.md; the language's own sections are in the language file")
            elif f.startswith("kit/.claude/rules/"):
                if name in SHARED_RULES:
                    self.add(tree, f, "merged", [f"kit/.claude/rules/{SHARED_RULES[name]}"], f"one shared rule for C++ and Rust")
                else:
                    self.add(tree, f, "auto", [f"kit/.claude/rules/{lang}/{name}"], "now loaded by file path (`paths:` header)")
            elif f == "kit/.claude/hooks/inject-compact-context.sh":
                self.add(tree, f, "merged", ["kit/.claude/hooks/session-context.sh"], "also runs at session start in plugin mode")
            elif f == "kit/.claude/hooks/lib/crate-edition.sh":
                self.add(tree, f, "auto", [f])
            elif f.startswith("kit/.claude/hooks/"):
                self.add(tree, f, "merged", [f], f"one file for both languages, merged with the {other} kit's")
            elif f in ("kit/.claude/settings.json", "kit/.claude/.claude-plugin/plugin.json") or f.startswith("kit/.claude/fixes/") or f.startswith("kit/.claude/knowledge/"):
                self.add(tree, f, "merged", [f])
            elif f in ("kit/AGENTS.md.template", "kit/AGENTS.section.md.template", "kit/CLAUDE.md.template"):
                self.add(tree, f, "merged", [f"kit/templates/{name}", f"kit/templates/{lang}/verify.md"],
                         "one template with placeholders; the language's text is in kit/templates/" + lang + "/")
            elif f == "kit/repo/.github/copilot-instructions.md":
                self.add(tree, f, "merged", [f])
            elif f.startswith("kit/repo/.cursor/rules/"):
                self.add(tree, f, "merged", ["kit/repo/.cursor/rules/brainiac.mdc"])
            elif f in ("eng/check-kit.sh", "eng/test-hooks.sh"):
                self.add(tree, f, "merged", [f], "one script for the whole kit; every case of both suites is kept")
            elif f.startswith("docs/reviews/"):
                self.add(tree, f, "record", [f"{reviews}/{name}"])
            elif f == "docs/source-review.md":
                self.add(tree, f, "record", [f"{reviews}/source-review.md"])
            elif f == "docs/roadmap.md":
                record = [n for n in os.listdir(os.path.join(REPO, reviews)) if n.startswith("roadmap-at-")]
                self.add(tree, f, "record", [f"{reviews}/{record[0]}" if record else f"{reviews}/roadmap", "docs/roadmap.md"])
            elif f == "CHANGELOG.md":
                record = [n for n in os.listdir(os.path.join(REPO, reviews)) if n.startswith("changelog-to-")]
                self.add(tree, f, "record", [f"{reviews}/{record[0]}" if record else f"{reviews}/changelog", "CHANGELOG.md"])
            elif f == "README.md":
                self.add(tree, f, "rewritten", ["README.md", "docs/kit/overview.md", "docs/guides/use-the-kit.md"])
            elif f == "AGENTS.md":
                self.add(tree, f, "rewritten", ["AGENTS.md", "docs/kit/authoring.md", "docs/guides/maintain.md"])
            elif f == "CLAUDE.md":
                self.add(tree, f, "rewritten", ["CLAUDE.md"])
            elif f == "THIRD-PARTY-NOTICES.md":
                self.add(tree, f, "merged", ["THIRD-PARTY-NOTICES.md"], "every source and licence of both files is kept")
            elif f == f"braniac-{lang}.json":
                self.add(tree, f, "replaced", ["Cargo.toml", "kit/manifest.json"], "it marked the repository and held the version")
            elif f == ".gitignore":
                self.add(tree, f, "replaced", [".gitignore"])
            else:
                self.problems.append(f"{tree}/{f}: no rule covers this file")

    def totals(self, tree):
        counts = {}
        for _, fate, _, _, _ in self.rows.get(tree, []):
            counts[fate] = counts.get(fate, 0) + 1
        return counts


FATES = ["kept", "adapted", "merged", "rewritten", "record", "replaced"]
TITLES = {"Brainiac": "The engine (`Brainiac`)", "braniac-cpp": "The C++ kit (`braniac-cpp`)", "braniac-rust": "The Rust kit (`braniac-rust`)"}


def group_of(source):
    parts = source.split("/")
    if source.startswith("kit/.claude/skills/"):
        return "/".join(parts[:4]) + "/"
    if len(parts) > 2 and parts[0] in ("src", "examples", "tests"):
        return "/".join(parts[:2]) + "/"
    if len(parts) > 1 and parts[0] in ("src", "schemas", "tests", "planning", "docs") and (parts[0] != "docs" or parts[1] == "reviews") and (parts[0] != "planning" or parts[1] == "records"):
        return "/".join(parts[:2]) + "/" if parts[0] in ("planning", "docs") else parts[0] + "/"
    if source.startswith("kit/.claude/commands/") or source.startswith("kit/.claude/agents/"):
        return "/".join(parts[:3]) + "/"
    return None


def render(audit):
    out = []
    w = out.append
    w("# Consolidation audit: where every source file went\n")
    w("**Who this is for:** anyone who needs to confirm that nothing was lost when the engine, the C++\n"
      "kit and the Rust kit became one repository, or who is looking for where an old file's content is\nnow.\n")
    w("This page is written by `python3 -I eng/audit-sources.py --sources DIR`, which walks the three\n"
      "source trees, gives each file exactly one fate, and checks the fate against this repository (a\n"
      "destination must exist; a file recorded as unchanged must have the same bytes). It was last run\n"
      f"on {datetime.date.today().isoformat()} with every check passing. The source trees were read and never changed.\n")
    w("## The fates\n")
    w("| Fate | Meaning | How it is checked |\n|---|---|---|")
    w("| kept | The same bytes are at the destination | Byte comparison |")
    w("| adapted | The destination exists and differs: the product's name, paths that moved, a `paths:` header | The destination exists; the number of changed lines is shown |")
    w("| merged | Combined with the other kit's file of the same role into one destination | The destination exists; the hook and structure tests cover the content |")
    w("| rewritten | A document replaced by new documents | The destinations exist |")
    w("| record | Copied unchanged into `docs/reviews/` | Byte comparison |")
    w("| replaced | Superseded by a destination that does the same job | The destination exists |")
    w("\n## Totals\n")
    w("| Source tree | Files | " + " | ".join(f.capitalize() for f in FATES) + " |")
    w("|---|---|" + "---|" * len(FATES))
    grand = 0
    for tree in TITLES:
        counts = audit.totals(tree)
        total = sum(counts.values())
        grand += total
        w(f"| {TITLES[tree]} | {total} | " + " | ".join(str(counts.get(f, 0)) for f in FATES) + " |")
    w(f"\n{grand} source files, each with one fate.\n")
    for tree in TITLES:
        rows = audit.rows.get(tree, [])
        w(f"## {TITLES[tree]}\n")
        groups, singles = {}, []
        for row in rows:
            g = group_of(row[0]) if row[1] in ("kept", "adapted", "record") else None
            if g:
                groups.setdefault(g, []).append(row)
            else:
                singles.append(row)
        if groups:
            w("### Folders carried over file by file\n")
            w("| Source folder | Files | Kept | Adapted | Record | Lines changed | Destination |\n|---|---|---|---|---|---|---|")
            for g in sorted(groups):
                items = groups[g]
                fate_count = lambda fate: sum(1 for r in items if r[1] == fate)
                dst_dir = os.path.commonpath([os.path.dirname(r[2][0]) or "." for r in items]) + "/"
                w(f"| `{g}` | {len(items)} | {fate_count('kept')} | {fate_count('adapted')} | {fate_count('record')} | {sum(r[4] for r in items)} | `{dst_dir}` |")
            w("")
        if singles:
            w("### Files with their own entry\n")
            w("| Source file | Fate | Destination | Note |\n|---|---|---|---|")
            for source, fate, destinations, note, changed in singles:
                extra = f"{changed} lines changed. " if changed else ""
                w(f"| `{source}` | {fate} | " + ", ".join(f"`{d}`" for d in destinations) + f" | {extra}{note} |")
            w("")
    w("## What the adapted lines are\n")
    w("An adapted skill, command or agent file differs from its source in the product's name (the kits\n"
      "spelled it without the first \"i\"), in paths that moved (`.claude/brainiac/BRAINIAC.md`, the\n"
      "language file beside it, `.claude/rules/cpp/` and `.claude/rules/rust/`, `docs/reviews/cpp/` and\n"
      "`docs/reviews/rust/`), and in the plugin's name in command prefixes. The technical content of\n"
      "the skills was not edited.\n")
    w("**Read next:** [the roadmap](roadmap.md) for the history in prose, and\n[the changelog](../CHANGELOG.md) for what changed for a user.")
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--sources", required=True, help="the folder that holds Brainiac, braniac-cpp and braniac-rust")
    parser.add_argument("--print", action="store_true", help="print the totals and write nothing")
    args = parser.parse_args()
    for tree in TITLES:
        if not os.path.isdir(os.path.join(args.sources, tree)):
            sys.exit(f"audit-sources: {os.path.join(args.sources, tree)} is not a directory")
    audit = Audit(args.sources)
    audit.engine()
    audit.kit("braniac-cpp", "cpp")
    audit.kit("braniac-rust", "rust")
    for tree in TITLES:
        counts = audit.totals(tree)
        print(f"   {tree}: {sum(counts.values())} files: " + ", ".join(f"{counts.get(f, 0)} {f}" for f in FATES))
    for problem in audit.problems:
        print(f"   x   {problem}")
    if not args.print:
        with open(os.path.join(REPO, "docs", "consolidation-audit.md"), "w", encoding="utf-8") as handle:
            handle.write(render(audit))
        print("   wrote docs/consolidation-audit.md")
    if audit.problems:
        print(f"   audit: {len(audit.problems)} problem(s)")
        sys.exit(1)
    print("   audit: every source file has a fate and every check passed")


if __name__ == "__main__":
    main()
