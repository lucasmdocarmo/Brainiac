# Writing and changing the kit

**Who this is for:** anyone who adds or edits a skill, a rule, a slash command or an agent in the
kit. For hooks, read [hooks.md](hooks.md).

The kit is trusted because what it says is right. This page gives the standard every change is
held to, the exact shape of each kind of file, and the checks that enforce the shape. After reading
it you can add a skill, a rule, a command or an agent and know when the change is finished.

## The standard

These rules apply to every file under `kit/`.

1. **Every C++ or Rust fact is verified before it is written.** Check it against a primary source:
   the language standard or reference (cppreference, the Rust Reference), the standard library
   documentation, or the tool's own manual. Cross-check anything surprising against a second
   primary source. A blog post, a book or your own memory is a lead, not a source.
2. **Every example is compiled.** With the installed toolchain, or through Compiler Explorer (GCC
   and Clang; MSVC where the code is portable) or the Rust Playground (stable, edition 2024, with
   rustfmt and Clippy; Miri for `unsafe` code). Say next to an example why it could not be
   compiled: a crate the Playground lacks, an operating-system interface, a target you do not have.
3. **A version-sensitive statement carries its version.** "CMake 3.24 or later", "GCC 14 and
   later", "Rust 1.81 or later", "edition 2024". A statement without a version is read as true
   everywhere.
4. **What could not be confirmed is left out or marked unverified.** Never written as fact.
5. **Books and other copyrighted sources are read, never copied.** A skill written from one is
   original wording and original code, with a `NOTICE.md` in the skill's folder that names the
   source and says how it was used. No pasted text, tables or listings.
6. **Content adapted from another project keeps its notice**, in `THIRD-PARTY-NOTICES.md` with its
   licence.
7. **A safety rule may be made more precise, never more permissive**, without the maintainer's
   agreement: git only with the user's authorization, no paid model usage, nothing published or
   installed outside the repository.
8. **Plain language.** Short sentences. The reason next to the rule. No marketing words. People
   read these files too.
9. **Each check is recorded.** The review log of a skill (`docs/reviews/cpp/<skill>.md` or
   `docs/reviews/rust/<skill>.md`) gets a dated entry: what was checked, against what, with which
   compiler, and what could not be verified. See [the review records](../reviews/README.md).

## The four kinds of file

### A skill

```text
kit/.claude/skills/<name>/
  SKILL.md           required: when to use the skill, the core rules, links into references/
  references/*.md    the depth, one topic per file; opened only when a task needs it
  NOTICE.md          only when a book or another project was used
```

`SKILL.md` starts with a header that has exactly two fields:

```yaml
---
name: rust-idioms
description: Everyday Rust idioms with the Rust version each one needs - ownership, borrowing
  and lifetimes, ... Use when writing or reviewing Rust code and you need the idiomatic form,
  the fix for a borrow-checker error, or the version that stabilised a feature.
---
```

- `name` equals the folder name. A Rust skill's name starts with `rust-` or contains `-rust`; any
  other skill is a C++ skill. That naming is how the manifest, the installer and the catalog tell
  the languages apart.
- `description` is what the agent reads to decide whether to load the skill, so it does two jobs:
  it says what the skill covers, and it says when to use it ("Use when ..."). Put the subject
  first: the catalog shows the text up to the first ` - `.

Keep `SKILL.md` short enough to read in one go and move detail into `references/`. The agent pays
context for `SKILL.md` every time the skill loads and for a reference only when it opens it.

Three C++ skills share nine reference files, each holding its own copy so that a skill is readable
alone. `eng/shared-copies.txt` lists them; `eng/check-kit.sh` fails when the copies differ and also
when two skill files are identical without being on the list.

### A rule

```text
kit/.claude/rules/<name>.md          applies in every repository
kit/.claude/rules/cpp/<name>.md      loaded when a C++ file is touched
kit/.claude/rules/rust/<name>.md     loaded when a Rust file is touched
```

A language rule starts with a header whose `paths:` list decides when Claude Code loads it:

```yaml
---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
description: >
  Rust hot paths in latency-critical code: ...
---
```

`paths:` is the only header field Claude Code acts on; `description` is for readers and for the
structure check. A shared rule has no `paths:` and is always loaded, so it costs context in every
session: keep shared rules few and short.

A rule is written as DO and DON'T lines, each with its rationale:

```markdown
- **DON'T** work around a guard that blocked a command (rewording it, wrapping it in another shell).
  Rationale: The guard stops commands that lose work. A block is a question for the user.
```

A rule states what to do. The reasoning at length, the alternatives and the examples belong in a
skill, and the rule points there.

### A slash command

```text
kit/.claude/commands/cpp-<job>.md  and  kit/.claude/commands/rust-<job>.md
```

```yaml
---
description: "Reviews a Rust change like a principal engineer: ..."
argument-hint: "[paths...] [--git [--base <ref> | --commit <sha> | --uncommitted]] [focus]"
---
```

The body is the procedure the agent follows: the rules for this run (what it may touch, which git
commands a flag authorizes), numbered steps, and the exact shape of the result. `$ARGUMENTS` is
replaced by what the user typed after the command name.

Commands come in pairs. Every `cpp-<job>` has a `rust-<job>` and the reverse; the structure check
fails on an unpaired command. The two files differ where the languages differ and nowhere else.

A command never grants itself authority. If it needs git, it names the read-only git commands that
a flag typed by the user authorizes, for that run only.

### An agent

```text
kit/.claude/agents/cpp-<role>.md  and  kit/.claude/agents/rust-<role>.md
```

```yaml
---
name: rust-code-reviewer
description: >-
  Read-only Rust reviewer for one area of a change: ...
model: opus
disallowedTools: Write, Edit, NotebookEdit, Agent
skills:
  - rust-code-review
---
```

- `model` is an alias (`opus`, `sonnet`, `haiku`), never a pinned version: an alias follows the
  newest model of its tier.
- `disallowedTools` is how a read-only agent is made read-only. A reviewer that cannot write
  cannot "fix" what it was asked to judge.
- `skills` lists the skills loaded into the agent's context at start. An agent starts empty, so
  list what it needs and no more.

Agents come in pairs like commands. An agent starts with an empty context and can cost as much as
a fresh session, so a command starts one only when the work is large, independent and needed back
as a conclusion.

## Worked example: adding a skill

Suppose you add a Rust skill about property testing.

1. **Create the folder** `kit/.claude/skills/rust-property-testing/` with `SKILL.md` and, if the
   subject needs depth, `references/`.
2. **Write the header.** `name: rust-property-testing`; a description that starts with the subject
   and ends with "Use when ...".
3. **Write the content to the standard above.** Compile every example. Note the crate versions
   your statements hold for.
4. **Start its review log** `docs/reviews/rust/rust-property-testing.md` with what you checked and
   how.
5. **Place it in the catalog.** Add the name to an area in `area_of` in
   `eng/gen-skill-catalog.sh`; without that it appears under "Not yet placed".
6. **Regenerate** the two generated files:

   ```bash
   bash eng/gen-manifest.sh
   ```

   ```bash
   bash eng/gen-skill-catalog.sh
   ```

7. **Update the counts.** The number of skills appears in the plugin description
   (`plugin.json`, `marketplace.json`) and in several documents. `bash eng/check-docs.sh` lists
   every document that states a count that is no longer true.
8. **Run the kit half of the gate:**

   ```console
   $ make check-kit
   ...
      kit check: 17 rules, 12 hook scripts, 35 skills, 18 agents, 22 commands OK
   ```

   That is today's line; after your addition the skill count is one higher.

## What the checks enforce

`bash eng/check-kit.sh` needs no network and no toolchain. It fails when:

| Check | Why it exists |
|---|---|
| A rule, agent or command has no header with a `description` | Claude Code and the catalog need it |
| A skill folder has no `SKILL.md`, or its `name` differs from the folder | A skill that cannot be found by name is never loaded |
| A `cpp-X` command or agent has no `rust-X` twin, or the reverse | The two languages offer the same jobs |
| `settings.json` or `hooks.json` names a hook script that does not exist, or a script does not parse | A missing guard is a silent hole |
| A backticked `.claude/...` path in the kit's Markdown points at nothing | The agent is sent to files that must exist |
| `Cargo.toml`, `plugin.json` and `kit/manifest.json` disagree on the version | One product, one version |
| The marketplace entry does not name the plugin or its folder | The plugin would not install |
| `kit/manifest.json` is stale | The installer copies what the manifest lists |
| Shared reference copies differ, or two other skill files are identical | Copies drift; accidental copies are mistakes |
| The product's old spelling appears | One name |

`bash eng/gen-skill-catalog.sh --check` fails when `docs/kit/skills.md` no longer matches the
skills' headers, and `bash eng/check-docs.sh` checks the documentation against the kit.

## What can go wrong

| What you see | Cause | What to do |
|---|---|---|
| `refers to .claude/…, which is not in the kit` | A path in backticks names a file that does not exist | Fix the path, or create the file |
| `kit/manifest.json is stale` | A file was added, removed or renamed under `kit/` | `bash eng/gen-manifest.sh` |
| `docs/kit/skills.md is stale` | A skill's header changed, or a skill was added | `bash eng/gen-skill-catalog.sh` |
| `says '35 skills' but the kit has: …` | A document states an old count | Correct the number in that document |
| A new skill shows under "Not yet placed" | It has no area | Add it to `area_of` in the catalog generator |
| A new Rust skill is installed for C++ repositories | Its name does not start with `rust-` or contain `-rust` | Rename the folder and the `name` field |

**Read next:** [the skill catalog](skills.md) to see the skills as a reader does, and
[maintaining the repository](../guides/maintain.md) for the whole gate and the release steps.
