# Brainiac

Brainiac is an engineering harness for C++ and Rust work done with AI. It has two parts:

- **The kit** makes a coding agent (Claude Code first; Codex, Copilot and Cursor through
  `AGENTS.md`) work safely and at a senior level in a C++ or Rust repository: rules it follows,
  verified knowledge it looks up, fixed procedures for review, debugging and optimisation, and
  hooks that stop the commands that lose work.
- **The engine** is a command-line program, `brainiac`, that runs an engineering task on a
  repository under control: it freezes the inputs, works in an isolated copy, lets a model only
  *propose* changes, applies them only within an explicit grant, runs the project's real build and
  tests, and keeps evidence of every step.

You can use either part without the other. This page shows what each does, gets you to a first
result with each, and tells you where to read next.

| | The kit | The engine |
|---|---|---|
| What it is | Markdown and shell scripts in `kit/` | A Rust program in `src/` |
| You use it by | Installing it into your repository, or as a Claude Code plugin | Building it and running `brainiac …` |
| It needs | `bash`; a coding agent | Rust 1.96.0; macOS for supervised command execution |
| State today | 35 skills, 22 slash commands, 18 agents, 7 hooks for C++ and Rust | The complete offline loop works; live model providers are implemented but not yet verified |

Version 0.5.0. What is built and what is planned is in the [roadmap](docs/roadmap.md).

## Part 1: the kit

### What changes when a repository has the kit

Without the kit, a coding agent has general knowledge and no rules. With it:

| Situation | Without the kit | With the kit |
|---|---|---|
| A push is rejected | The agent may try `git push --force` | Git is never run without your authorization, and the force push is blocked by a hook |
| The agent wants a clean build | It may `rm -rf` the wrong directory | Only this repository's build output may be deleted; anything else is a question for you |
| A C++ or Rust fact matters | Recalled from memory, sometimes wrong for your standard or edition | Looked up in a skill whose statements were checked against primary sources and compiled |
| An edit touches an unformatted file | The whole file may be reformatted | A file is formatted after an edit only if it was formatted before |
| `cargo test some_filter` matches nothing | "Tests pass" | The agent is told the run checked nothing |
| You ask for a review | Free-form comments | `/cpp-review` or `/rust-review`: findings P0 to P3 with file and line, then a verdict |

### Try it in two minutes

Install the `brainiac` command once, from a checkout of this repository. It needs the Rust
toolchain and no network:

```bash
cargo install --path . --locked --offline
```

Then, in your own project (the example is a C++ repository at `/work/orderbook`):

```console
$ cd /work/orderbook
$ brainiac init --dry-run
Brainiac kit 0.5.0 for C++ -> /work/orderbook
   would copy 313 files, 0 are already the same, 0 of yours differ and would be kept
$ brainiac init
Brainiac kit 0.5.0 for C++ -> /work/orderbook
   313 copied, 0 already the same, 0 kept
   Next: open the project in Claude Code and type /<skill>. List them: brainiac skills
   Check the install any time: brainiac doctor
```

`brainiac init` reads the language from the project (here a `CMakeLists.txt`; a `Cargo.toml` means
Rust; both mean both) and the kit travels inside the `brainiac` binary, so there is nothing else to
point it at. It never replaces a file of yours that differs, and it runs no git command. Open
Claude Code in the repository and type `/cpp-validate`.

The five commands for every day:

| Command | What it does |
|---|---|
| `brainiac init` | Puts the kit into the current project. `--lang cpp\|rust\|both` names the language, `--skill NAME` (repeatable) installs only the skills you name, `--dry-run` shows what would happen |
| `brainiac skills` | Lists the 35 skills with what each is for; `--lang rust` shows one language |
| `brainiac skill show NAME` | Prints one skill: for a chat or an agent in a project that has no kit |
| `brainiac doctor` | Checks the kit in a project: every file, the hooks, and the tools on your `PATH`. Exit status 3 when something is wrong |
| `brainiac help [COMMAND]` | The overview, or every form of one command with what it does |

On a terminal the output is coloured: C++ in blue, Rust in orange. Colour is off when the output
is piped, and `NO_COLOR=1` turns it off everywhere. Add `--json` to any of them for a JSON document
an agent or a script can read.

Without a Rust toolchain, `bash eng/install-kit.sh --project /work/orderbook --lang cpp` installs
the same files; a test keeps the two identical.

To see a guard work without Claude Code, send it what Claude Code would send:

```console
$ echo '{"tool_input":{"command":"cargo test && git push --force origin main"}}' | bash kit/.claude/hooks/pre-bash-guard.sh
BLOCKED: Force push detected. Use regular push or discuss with the user first.
$ echo '{"tool_input":{"command":"grep -rn \"git push --force\" docs/"}}' | bash kit/.claude/hooks/pre-bash-guard.sh
$ echo $?
0
```

The first command is blocked because it *runs* a force push. The second only *mentions* one, as a
search pattern, and is allowed. The guard decides by the commands a line runs, not by its text.

Prefer a plugin? `claude plugin marketplace add lucasmdocarmo/Brainiac`, then
`claude plugin install brainiac@brainiac`. The differences are in [the plugin page](docs/kit/plugin.md).

### What is in the kit

| Part | Count | What it is |
|---|---|---|
| Foundation files | 3 | `BRAINIAC.md` (rules for every repository) and one file per language with five foundations and the commands that verify a change |
| Rules | 17 rules | 4 shared; 7 for C++ and 6 for Rust, loaded only when a file of that language is touched |
| Skills | 35 skills | 23 for C++ and 12 for Rust: from everyday idioms to allocators, lock-free queues, kernel tuning and security hardening |
| Slash commands | 22 slash commands | The same eleven jobs per language: `review`, `security-review`, `validate`, `hot-path-audit`, `design`, `fix-build`, `debug`, `feature`, `refactor`, `optimize`, `benchmark` |
| Agents | 18 agents | Nine roles per language that the commands start for large, independent parts of a job |
| Hooks | 7 hooks | 3 guards (destructive commands, paid model usage, secrets and lockfiles) and 4 helpers (format, test summary, session context) |

Read [the kit overview](docs/kit/overview.md) for how these fit together, and
[use the kit](docs/guides/use-the-kit.md) for the full walkthrough.

## Part 2: the engine

### The idea

An AI model that edits a repository directly can do anything the process can do, and afterwards
nobody can say exactly what it did or what it was checked against. The engine separates the
roles:

1. **You** (the operator) decide what a run may do and write that down as a *grant*.
2. **The model** (the reasoning backend) proposes typed operations: a patch, a command, a check.
   It has no way to act.
3. **The engine** checks each proposal against the grant, performs it in an isolated workspace,
   records what it intended before the effect and what happened after, and refuses when it cannot
   tell.

Every result is bound to the exact inputs it was produced from. If the source changes, the
evidence is stale and the engine says so.

```text
   request
      │
      ▼
   inspect ─► snapshot ─► workspace ─► specification ─► task plan
                                                            │
        ┌───────────────────────────────────────────────────┘
        ▼
   workflow:  step ─► patch / command / check ─► verification ─► review ─► complete ─► export
        ▲                      │
        └── retry / repair ◄───┘          every arrow is journaled; every artifact has a digest
```

Today this loop runs offline with a *scripted* backend: a file of prepared answers that stands in
for a model, which makes every run repeatable and free. Adapters for live providers exist and are
tested against recorded streams; their acceptance against a live provider is pending
(see the [roadmap](docs/roadmap.md)).

### Build it

```bash
make check-engine
```

That formats, lints, builds and tests the engine from the locked dependencies, offline. The binary
is `target/debug/brainiac`. The examples in the documentation write `brainiac`, so put it on your
`PATH` or define an alias:

```bash
alias brainiac="$PWD/target/debug/brainiac"
```

### First commands

```console
$ brainiac --version
brainiac 0.5.0
$ brainiac blueprint validate --file examples/blueprints/cpp-feature.json
{
  "digestScheme": "brainiac-blueprint-sha256/v1",
  "name": "cpp-feature",
  "schema": "brainiac-blueprint-check/v1",
  "sha256": "e4612e48c0c8f7c37d3bcd540419b110d6ccc46c6b8c4890df68a4c6942be170",
  "stage": "structural"
}
```

The engine's commands print JSON, and most documents name their schema. (The five daily commands
above print text for a person, and JSON with `--json`.) Bad input is answered with a document
too, carrying a stable error code; here the exit status is 2 (the exit statuses are explained in
[engineering standards](docs/engine/engineering-standards.md)):

```console
$ echo '{"broken":' | brainiac protocol check
{"schema":"brainiac-protocol/v1","body":{"error":"invalid_message"}}
$ echo $?
2
```

`brainiac --help` lists the commands, and `brainiac --json` prints the same list for programs. The
table of all of them, with the document that explains each, is in
[the engine index](docs/engine/README.md). To run the whole loop on a small project, follow
[run the offline loop](docs/guides/run-the-offline-loop.md).

### Two commands cost money

`brainiac provider live` and `brainiac provider smoke` call a model provider with the operator's
own account. Only the operator runs them. No check in this repository does, and the kit's billing
guard stops a coding agent from running them.

## Repository map

```text
kit/          the kit: kit/.claude is what lands in a repository's .claude/
src/          the engine
schemas/      the JSON schema of every document the engine reads or writes
tests/        the engine's tests
examples/     input files for the engine's commands
planning/     the backlog (tasks.json), views generated from it, and the records of closed tasks
docs/         the documentation
eng/          maintenance scripts: checks, tests, generators, the kit installer
templates/    blank forms for decision records, task records and reports
```

## Documentation

| If you want to | Read |
|---|---|
| Use the kit in your repository | [docs/guides/use-the-kit.md](docs/guides/use-the-kit.md) |
| Understand the kit's parts | [docs/kit/overview.md](docs/kit/overview.md), then the [skill catalog](docs/kit/skills.md) |
| Know exactly what the hooks block | [kit/.claude/hooks/README.md](kit/.claude/hooks/README.md) |
| Run the engine end to end | [docs/guides/run-the-offline-loop.md](docs/guides/run-the-offline-loop.md) |
| Understand the engine | [docs/architecture.md](docs/architecture.md), then [docs/engine/README.md](docs/engine/README.md) |
| Know what is built and what is next | [docs/roadmap.md](docs/roadmap.md) |
| Know why it is built this way | [docs/requirements.md](docs/requirements.md) and [docs/decisions.md](docs/decisions.md) |
| Change this repository | [AGENTS.md](AGENTS.md), then [docs/guides/maintain.md](docs/guides/maintain.md) |
| See what changed in a version | [CHANGELOG.md](CHANGELOG.md) |

## Checking the repository

```bash
make check
```

One gate for both parts: the engine's format, lint, build, tests and crash probe; the kit's
structure check, 941 hook cases and 58 installer cases; and a check that this documentation
matches the repository. See [maintain](docs/guides/maintain.md).

## Safety rules for anyone working here

No git command without the user's authorization for that action. No paid model usage. Nothing
published or installed outside the repository. They are spelled out in [AGENTS.md](AGENTS.md), and
the kit gives the same rules to every repository that uses it.

## Third-party content

The kit includes content adapted from two MIT-licensed projects. Sources and licences are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
