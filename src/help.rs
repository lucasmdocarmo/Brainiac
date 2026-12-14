//! The help texts: a short grouped overview, and every form of one command with what it does.
//! One table, [`ENTRIES`], feeds both, so a command is described in exactly one place.

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Terminal colour. Off gives plain text, byte for byte. C++ is blue, Rust is orange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint(pub bool);

impl Paint {
    fn wrap(self, code: &str, text: &str) -> String {
        if self.0 {
            format!("\u{1b}[{code}m{text}\u{1b}[0m")
        } else {
            text.to_owned()
        }
    }
    pub fn cpp(self, text: &str) -> String {
        self.wrap("38;5;33", text)
    }
    pub fn rust(self, text: &str) -> String {
        self.wrap("38;5;208", text)
    }
    pub fn bold(self, text: &str) -> String {
        self.wrap("1", text)
    }
    pub fn dim(self, text: &str) -> String {
        self.wrap("2", text)
    }
    pub fn good(self, text: &str) -> String {
        self.wrap("32", text)
    }
    pub fn bad(self, text: &str) -> String {
        self.wrap("31", text)
    }
    /// Colours the two language names, and the words that stand for them in a usage line.
    pub fn languages(self, text: &str) -> String {
        if !self.0 {
            return text.to_owned();
        }
        text.replace("C++", &self.cpp("C++"))
            .replace("Rust", &self.rust("Rust"))
            .replace(
                "cpp|rust|both",
                &format!("{}|{}|both", self.cpp("cpp"), self.rust("rust")),
            )
            .replace(
                "cpp|rust]",
                &format!("{}|{}]", self.cpp("cpp"), self.rust("rust")),
            )
            .replace(
                "(cargo, cmake-ctest)",
                &format!("({}, {})", self.rust("cargo"), self.cpp("cmake-ctest")),
            )
            .replace(
                "cargo|cmake-ctest",
                &format!("{}|{}", self.rust("cargo"), self.cpp("cmake-ctest")),
            )
    }
}

/// One form of a command: what follows `brainiac `, and what it does.
pub struct Entry {
    pub usage: &'static str,
    pub about: &'static str,
}

impl Entry {
    /// The command word: the first word of the usage.
    pub fn word(&self) -> &'static str {
        self.usage.split(' ').next().unwrap_or(self.usage)
    }
}

const fn e(usage: &'static str, about: &'static str) -> Entry {
    Entry { usage, about }
}

/// The commands for everyday use, in the order the overview shows them.
const DAILY: &[(&str, &str)] = &[
    (
        "init",
        "Put the kit into a project: rules, skills, commands, agents and hooks",
    ),
    ("skills", "List the kit's skills and what each is for"),
    (
        "skill show",
        "Print one skill, to read or to hand to a chat or an agent",
    ),
    (
        "doctor",
        "Check a project's kit, its hooks and the tools on your PATH",
    ),
    ("help", "This overview, or every form of one command"),
];

/// The engine's command words, in the order a run uses them.
const ENGINE: &[(&str, &str)] = &[
    (
        "inspect",
        "What a project is: Git state, languages, build files",
    ),
    (
        "blueprint",
        "The document that describes a workflow: schema, validate, check",
    ),
    ("toolchain", "Identify a compiler or build tool by digest"),
    (
        "policy",
        "Ask whether one action would be allowed; performs nothing",
    ),
    (
        "snapshot",
        "Freeze a project and its configuration; verify it later",
    ),
    (
        "workspace",
        "Create or remove the isolated copy a run works in",
    ),
    (
        "candidate",
        "What the workspace now differs in from the snapshot",
    ),
    (
        "patch",
        "Preview, apply or reconcile a change to a workspace",
    ),
    ("command", "Run one supervised command in a workspace"),
    (
        "check",
        "Plan and run a build or test check (cargo, cmake-ctest)",
    ),
    (
        "verify",
        "Decide from recorded evidence whether requirements are met",
    ),
    (
        "spec",
        "Turn a request into a checked feature specification",
    ),
    ("plan", "Turn a specification into a checked task plan"),
    ("context", "Select the files a model request may carry"),
    (
        "skill",
        "Show a kit skill; check and select engine skill packages",
    ),
    (
        "script",
        "Prepared answers that stand in for a model, offline",
    ),
    (
        "workflow",
        "Run a task plan step by step: start, step, review, complete, export",
    ),
    ("evidence", "Store and verify evidence by digest"),
    ("journal", "Recover the action journal after a restart"),
    (
        "provider",
        "Model providers: schemas, offline replay, budgets (two forms are paid)",
    ),
    ("protocol", "Validate one protocol frame"),
];

/// Every form of every command.
pub const ENTRIES: &[Entry] = &[
    e(
        "init [--project DIR] [--lang cpp|rust|both] [--skill NAME]... [--dry-run]",
        "Puts the kit into DIR/.claude and creates AGENTS.md and CLAUDE.md. DIR is the current \
         folder unless named. The language is read from the project (Cargo.toml, CMakeLists.txt, \
         ...) unless named. --skill limits the skills to the ones named. Never replaces a file of \
         yours; running it again changes nothing",
    ),
    e(
        "skills [--lang cpp|rust]",
        "Lists the kit's skills by language, with what each is for",
    ),
    e(
        "skill show NAME",
        "Prints one kit skill. In Claude Code, after init, type /NAME instead",
    ),
    e(
        "doctor [--project DIR]",
        "Checks the kit in a project: every file, the hooks the settings name, and the tools on \
         your PATH. Changes nothing. Exit status 3 when something is wrong",
    ),
    e(
        "help [COMMAND]",
        "Shows the overview, or every form of one command",
    ),
    e(
        "inspect --project ROOT [--require-clean]",
        "Reports what a project is: its Git state, languages, build files and existing \
         engineering setup. Changes nothing",
    ),
    e(
        "blueprint schema",
        "Prints the schema of a Blueprint, the document that describes a workflow and its inputs",
    ),
    e(
        "blueprint validate --file PATH",
        "Checks a Blueprint's structure and prints its digest",
    ),
    e(
        "blueprint check --bundle DIR --file REL [--plan REL]",
        "Checks a Blueprint in its bundle against a plan: the semantic stage",
    ),
    e(
        "toolchain schema",
        "Prints the schema of a toolchain description",
    ),
    e(
        "toolchain inspect --executable ABSOLUTE_PATH",
        "Identifies an executable by absolute path and digest",
    ),
    e(
        "policy check --request FILE --context FILE [--store DIR]",
        "Evaluates one action request against a context and prints the decision. Performs nothing",
    ),
    e(
        "snapshot capture --project ROOT --bundle DIR --file REL --plan REL --policy REL --store DIR",
        "Freezes a project and its configuration into a snapshot in a store",
    ),
    e(
        "snapshot verify --project ROOT --bundle DIR --file REL --plan REL --policy REL --store DIR --id SHA256",
        "Checks that a project still matches a snapshot",
    ),
    e(
        "workspace create --root DIR --run ID --store DIR --snapshot SHA256",
        "Creates the isolated per-run workspace from a snapshot",
    ),
    e(
        "workspace cleanup --root DIR --run ID",
        "Removes a run's workspace",
    ),
    e(
        "candidate inspect --root DIR --run ID",
        "Reports the workspace's current candidate: what differs from the snapshot",
    ),
    e("patch schema", "Prints the schema of a patch proposal"),
    e(
        "patch preview --root DIR --run ID --file FILE",
        "Shows what a patch would change in a workspace, without changing it",
    ),
    e(
        "patch apply --root DIR --run ID --journal DIR --file FILE --request FILE --grant FILE --attempt ID",
        "Applies a revision-checked patch to a workspace under a grant, journaled",
    ),
    e(
        "patch reconcile --root DIR --run ID --journal DIR --attempt ID",
        "Settles a patch attempt whose outcome is unknown after a crash",
    ),
    e("command schema", "Prints the schema of a command request"),
    e(
        "command run --root DIR --run ID --journal DIR --file FILE --request FILE --grant FILE --attempt ID",
        "Runs one supervised command in a workspace under a grant",
    ),
    e("check schema", "Prints the schema of a check"),
    e(
        "check options-schema",
        "Prints the schema of the options a check plan takes",
    ),
    e(
        "check inspect --root DIR --run ID --adapter cargo|cmake-ctest",
        "Reports what a check adapter finds in a workspace",
    ),
    e(
        "check plan --root DIR --run ID --file OPTIONS --toolchain FILE",
        "Produces the exact commands a check will run, for a toolchain",
    ),
    e(
        "check run --root DIR --run ID --journal DIR --file FILE --request FILE --grant FILE --attempt ID",
        "Runs a planned check under a grant and records the result",
    ),
    e(
        "verify schema | request-schema",
        "Print the schemas of a verification profile and of a verification request",
    ),
    e(
        "verify evaluate --root DIR --run ID --store DIR --journal DIR --file FILE",
        "Decides from recorded evidence whether a profile's requirements are satisfied",
    ),
    e(
        "spec input-schema | draft-schema | schema",
        "Print the schemas of a specification's input, draft and final form",
    ),
    e(
        "spec prepare --root DIR --run ID --store DIR --file INPUT",
        "Binds a request to a run and its snapshot, ready for drafting",
    ),
    e(
        "spec plan --root DIR --run ID --store DIR --file INPUT --bundle DIR --script REL",
        "Obtains a draft specification from the backend and validates it into the final artifact",
    ),
    e(
        "plan input-schema | draft-schema | schema",
        "Print the schemas of a task plan's input, draft and final form",
    ),
    e(
        "plan prepare --root DIR --run ID --store DIR --file INPUT",
        "Binds a specification to a run, ready for planning",
    ),
    e(
        "plan generate --root DIR --run ID --store DIR --file INPUT --bundle DIR --script REL",
        "Obtains a draft task plan from the backend and validates it into the final artifact",
    ),
    e("context schema", "Prints the schema of a context selection"),
    e(
        "context select --root WORKSPACES --run ID --store STORE --file INPUT --grant GRANT",
        "Selects, within byte limits and under a grant, the context a request may carry",
    ),
    e(
        "skill schema",
        "Prints the schema of an engine skill package's manifest",
    ),
    e(
        "skill check --bundle DIR --file REL",
        "Validates an engine skill package in its bundle",
    ),
    e(
        "skill selection-schema | request-schema",
        "Print the schemas of a skill selection and of its request",
    ),
    e(
        "skill select --root DIR --run ID --store DIR --file FILE",
        "Selects the skills for a task and locks the selection",
    ),
    e(
        "skill verify-lock --root DIR --run ID --store DIR --file FILE --id SHA256",
        "Checks that a locked selection still matches the skills on disk",
    ),
    e(
        "script schema | request-schema",
        "Print the schemas of a reasoning script and of a reasoning request",
    ),
    e(
        "script check --bundle DIR --file REL",
        "Validates a script in its bundle",
    ),
    e(
        "script request-digest --bundle DIR --file REL",
        "Prints the digest that binds a request to its scripted answer",
    ),
    e(
        "script replay --bundle DIR --file REL --requests REL",
        "Replays requests against a script and reports each answer",
    ),
    e(
        "workflow start --root DIR --run ID --journal DIR --store DIR --plan SHA256",
        "Starts a run from an accepted task plan",
    ),
    e(
        "workflow status|next|diagnose --root DIR --run ID --journal DIR --store DIR",
        "Report the run's state, what it needs next, or why it is blocked",
    ),
    e(
        "workflow step --root DIR --run ID --journal DIR --store DIR --file PACKET --grant FILE",
        "Performs one step from a packet, under a grant",
    ),
    e(
        "workflow retry|repair|cancel --root DIR --run ID --journal DIR --store DIR --file DECISION",
        "Apply a recorded decision to a failed or blocked run",
    ),
    e(
        "workflow review-prepare --root DIR --run ID --journal DIR --store DIR",
        "Prepares the material for the independent review",
    ),
    e(
        "workflow review|review-dispose --root DIR --run ID --journal DIR --store DIR --file INPUT --grant HOST_REVIEW_GRANT",
        "Record a review under a review grant, or the dispositions of its findings",
    ),
    e(
        "workflow review-schema",
        "Prints the schema of a review draft",
    ),
    e(
        "workflow disposition-digest --file DISPOSITIONS",
        "Prints the digest that binds a set of dispositions",
    ),
    e(
        "workflow complete|export --root DIR --run ID --journal DIR --store DIR",
        "Check everything completion requires, or write the immutable result of a completed run",
    ),
    e(
        "evidence record --store DIR --metadata FILE [--redactions FILE] < payload",
        "Stores a payload as evidence with its metadata and digest",
    ),
    e(
        "evidence verify --store DIR --id SHA256 --binding FILE",
        "Checks stored evidence against a binding",
    ),
    e(
        "journal recover --root DIR",
        "Reports and reconciles the action journal after a restart",
    ),
    e(
        "provider schema | route-schema | budget-schema | egress-schema | http-schema | live-schema",
        "Print the schemas of provider events, a route, a budget, an egress policy, HTTP options \
         and a live host configuration",
    ),
    e(
        "provider normalize --file EVENTS --request REQUEST --route ROUTE",
        "Turns recorded provider events into the normalized stream for a request and route",
    ),
    e(
        "provider egress-check --file CONFIG",
        "Validates an egress policy",
    ),
    e(
        "provider budget-status --root LEDGER --run run:ID --config CONFIG",
        "Reports a run's budget from the ledger",
    ),
    e(
        "provider replay --root LEDGER --run run:ID --config CONFIG --file EVENTS --request REQUEST --role ROLE",
        "Replays recorded events through routing and budgets, offline",
    ),
    e(
        "provider wire-replay --file SSE --request REQUEST --route ROUTE --config HTTP_OPTIONS",
        "Replays recorded wire bytes through an HTTP adapter's parser, offline",
    ),
    e(
        "provider live --file HOST_CONFIG --request REQUEST",
        "Paid. Sends one request to a live provider on the operator's account",
    ),
    e(
        "provider smoke --file HOST_CONFIG",
        "Paid. Runs the live acceptance check for a provider adapter",
    ),
    e(
        "protocol check < frame.json",
        "Validates one protocol frame read from standard input",
    ),
];

fn row(paint: Paint, name: &str, about: &str) -> String {
    format!(
        "  {}{} {}\n",
        paint.bold(name),
        " ".repeat(11usize.saturating_sub(name.len())),
        paint.languages(about)
    )
}

/// The short overview printed by `brainiac`, `brainiac --help` and `brainiac help`.
pub fn overview(paint: Paint) -> String {
    let mut out = paint.languages(&format!(
        "{} {VERSION}  an engineering harness for C++ and Rust\n\n",
        paint.bold("Brainiac")
    ));
    out.push_str("Usage: brainiac <command> [options] [--json]\n");
    out.push_str("       brainiac help <command>     every form of one command, explained\n\n");
    out.push_str(&paint.bold("Daily use"));
    out.push('\n');
    for (name, about) in DAILY {
        out.push_str(&row(paint, name, about));
    }
    out.push('\n');
    out.push_str(&paint.bold("Start in a project"));
    out.push('\n');
    out.push_str(&paint.languages(
        "  cd my-project && brainiac init       the language is detected: C++, Rust or both\n",
    ));
    out.push_str(
        "  brainiac init --skill cpp-testing    only that skill, with the rules and hooks\n",
    );
    out.push_str("  brainiac skills                      then type /<skill> in Claude Code\n\n");
    out.push_str(&paint.bold("Engine"));
    out.push_str(
        &paint.dim(
            "  one controlled run on a repository, with evidence; in the order a run uses them",
        ),
    );
    out.push('\n');
    for (name, about) in ENGINE {
        out.push_str(&row(paint, name, about));
    }
    out.push('\n');
    out.push_str(&paint.dim(
        "Add --json for a JSON document. Exit status: 0 done, 2 refused, 3 not satisfied, 1 I/O error.",
    ));
    out
}

/// Breaks text into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("starts with one line");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// Every form of one command word, or `None` when the word names no command.
pub fn topic(word: &str, paint: Paint) -> Option<String> {
    let mut out = String::new();
    for entry in ENTRIES.iter().filter(|entry| entry.word() == word) {
        out.push_str(&format!(
            "  {} {}\n",
            paint.bold("brainiac"),
            paint.languages(entry.usage)
        ));
        for line in wrap(entry.about, 88) {
            out.push_str(&format!("      {}\n", paint.dim(&line)));
        }
    }
    if out.is_empty() {
        return None;
    }
    let summary = DAILY
        .iter()
        .chain(ENGINE)
        .find(|(name, _)| *name == word)
        .map_or("", |(_, about)| about);
    Some(format!(
        "{}  {summary}\n\n{}",
        paint.bold(&format!("brainiac {word}")),
        out.trim_end_matches('\n')
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_overview_word_has_entries_and_every_entry_is_reachable() {
        for (name, _) in DAILY.iter().chain(ENGINE) {
            let word = name.split(' ').next().unwrap();
            assert!(topic(word, Paint(false)).is_some(), "{word}");
        }
        for entry in ENTRIES {
            assert!(
                DAILY
                    .iter()
                    .chain(ENGINE)
                    .any(|(name, _)| name.split(' ').next() == Some(entry.word())),
                "{} is in no overview section",
                entry.usage
            );
        }
    }

    #[test]
    fn long_descriptions_wrap_at_spaces_and_lose_nothing() {
        let lines = wrap("one two three four", 9);
        assert_eq!(lines, ["one two", "three", "four"]);
        for entry in ENTRIES {
            let lines = wrap(entry.about, 88);
            assert!(lines.iter().all(|l| l.chars().count() <= 88));
            assert_eq!(lines.join(" "), entry.about);
        }
    }

    #[test]
    fn plain_output_has_no_escape_and_coloured_output_differs_only_by_escapes() {
        let plain = overview(Paint(false));
        assert!(!plain.contains('\u{1b}'));
        let mut coloured = overview(Paint(true));
        for code in ["38;5;33", "38;5;208", "1", "2", "0"] {
            coloured = coloured.replace(&format!("\u{1b}[{code}m"), "");
        }
        assert_eq!(plain, coloured);
    }
}
