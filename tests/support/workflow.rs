#![allow(dead_code)]
use brainiac_core::{
    authority::Effect,
    executor::Control,
    journal::Admission,
    patch,
    policy::*,
    protocol::records::*,
    supervisor::{self, Packet, Supervisor, Work},
};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};
#[path = "planning.rs"]
pub mod fixture;
pub fn setup(language: &str) -> (fixture::Fixture, PathBuf, String) {
    let f = fixture::Fixture::new(language);
    let journal = f.tmp.path().join("journal");
    fs::create_dir(&journal).unwrap();
    let id = {
        let l = f.lease();
        let input = f.input(&l);
        let mut d = fixture::draft();
        d["tasks"][2]["budget"]["wallTimeSeconds"] = json!(180);
        f.run(&l, &input, d).id
    };
    (f, journal, id)
}
pub fn design(s: &Supervisor, name: &str) -> Packet {
    let t = s.next().unwrap();
    let content =
        "Preserve existing parser API, use checked arithmetic and test the declared boundaries."
            .to_string();
    let v = s.report().unwrap();
    let sha = hash_bytes(content.as_bytes());
    Packet {
        api_version: "brainiac-workflow-packet/v1".into(),
        sequence: t.sequence(),
        task: t.task().clone(),
        script: None,
        action: ResolvedAction {
            proposal: ActionProposal {
                id: format!("action:{name}").try_into().unwrap(),
                task: t.task().clone(),
                run: "run:test".to_string().try_into().unwrap(),
                snapshot: v["state"]["candidate"]
                    .as_str()
                    .unwrap()
                    .to_string()
                    .try_into()
                    .unwrap(),
                operation: Operation::RecordDesign {
                    content: sha.clone(),
                },
                effects: vec![Effect::ExportEvidence],
            },
            configuration: s.lease().record.configuration.clone().try_into().unwrap(),
            tool: supervisor::design_tool(),
            artifact: sha,
            environment: "local".into(),
            resources: vec![Resource {
                area: Area::Evidence,
                name: "design".into(),
            }],
            timeout_ms: 1000,
        },
        work: Work::Design { content },
    }
}
pub fn hash_bytes(bytes: &[u8]) -> Digest {
    use sha2::{Digest as _, Sha256};
    format!("{:x}", Sha256::digest(bytes)).try_into().unwrap()
}
pub fn run(s: &mut Supervisor, p: &Packet, revoked: bool) -> Result<Value, &'static str> {
    let cancel = AtomicBool::new(false);
    run_with_cancel(s, p, revoked, &cancel)
}
pub fn run_with_cancel(
    s: &mut Supervisor,
    p: &Packet,
    revoked: bool,
    cancel: &AtomicBool,
) -> Result<Value, &'static str> {
    let a = &p.action;
    let scope = Scope {
        effects: a.proposal.effects.clone(),
        resources: a.resources.clone(),
        max_timeout_ms: a.timeout_ms,
        approval_required: false,
        isolation: vec![
            Isolation::Filesystem,
            Isolation::Network,
            Isolation::ProcessTree,
        ],
    };
    let host = HostAuthority {
        id: "grant:workflow".to_string().try_into().unwrap(),
        revision: 1,
        expires_at_ms: u64::MAX,
        revoked,
        scope: scope.clone(),
    };
    let context = Context {
        host: &host,
        project: &scope,
        run: &scope,
        backend: &scope,
        snapshot: &a.proposal.snapshot,
        configuration: &a.configuration,
        run_id: &a.proposal.run,
    };
    let admission = Admission {
        context: &context,
        approval: None,
        now_ms: 1,
    };
    let reviewed = canonical_hash(a);
    let t = s.next()?;
    s.step(
        &t,
        p,
        &admission,
        &Control {
            cancel,
            reviewed_action: &reviewed,
            secrets: &[],
        },
    )
}
pub fn edit(s: &Supervisor, language: &str) -> Packet {
    let t = s.next().unwrap();
    let path = if language == "rust" {
        "parser/src/lib.rs"
    } else {
        "src/parser_tests.cpp"
    };
    let original = fs::read(s.lease().root.join("source").join(path)).unwrap();
    let content = String::from_utf8(original.clone()).unwrap() + "\n// Workflow fixture change.\n";
    let p = patch::Patch {
        api_version: "brainiac-patch/v1".into(),
        base: s.report().unwrap()["state"]["candidate"]
            .as_str()
            .unwrap()
            .to_string()
            .try_into()
            .unwrap(),
        changes: vec![patch::Change {
            path: path.into(),
            before: Some(hash_bytes(&original)),
            after: Some(content),
            executable: false,
        }],
    };
    let a = ResolvedAction {
        proposal: ActionProposal {
            id: "action:implementation".to_string().try_into().unwrap(),
            task: t.task().clone(),
            run: "run:test".to_string().try_into().unwrap(),
            snapshot: p.base.clone(),
            operation: Operation::Patch { diff: p.digest() },
            effects: vec![Effect::ReadSource, Effect::PatchSource],
        },
        configuration: s.lease().record.configuration.clone().try_into().unwrap(),
        artifact: p.digest(),
        tool: patch::tool_digest(),
        environment: "local".into(),
        resources: vec![
            Resource {
                area: Area::SourceRead,
                name: path.into(),
            },
            Resource {
                area: Area::SourcePatch,
                name: path.into(),
            },
        ],
        timeout_ms: 1000,
    };
    Packet {
        api_version: "brainiac-workflow-packet/v1".into(),
        sequence: t.sequence(),
        task: t.task().clone(),
        action: a,
        work: Work::Patch(p),
        script: None,
    }
}

#[cfg(target_os = "macos")]
pub fn sleep_packet(s: &Supervisor, name: &str) -> Packet {
    use brainiac_core::{executor::CommandSpec, toolchain::Tool};
    let tool = Tool::inspect(std::path::Path::new("/bin/sleep")).unwrap();
    let t = s.next().unwrap();
    let command = CommandSpec {
        api_version: "brainiac-command/v1".into(),
        executable: tool.path,
        executable_sha256: tool.sha256.clone(),
        argv: vec!["60".into()],
        env: Default::default(),
        source_reads: vec!["parser".into()],
        build_directory: "out".into(),
        scratch_directory: "tmp".into(),
        cwd: "build".into(),
        timeout_ms: 30000,
        output_limit: 4096,
        isolation: "macos-reviewed-cooperative/v1".into(),
    };
    let a = ResolvedAction {
        proposal: ActionProposal {
            id: format!("action:{name}").try_into().unwrap(),
            task: t.task().clone(),
            run: "run:test".to_string().try_into().unwrap(),
            snapshot: s.report().unwrap()["state"]["candidate"]
                .as_str()
                .unwrap()
                .to_string()
                .try_into()
                .unwrap(),
            operation: Operation::Command {
                spec: command.digest(),
            },
            effects: vec![Effect::ReadSource, Effect::ExecuteProcess],
        },
        configuration: s.lease().record.configuration.clone().try_into().unwrap(),
        tool: tool.sha256,
        artifact: command.digest(),
        environment: "local".into(),
        resources: command.resources(),
        timeout_ms: command.timeout_ms,
    };
    Packet {
        api_version: "brainiac-workflow-packet/v1".into(),
        sequence: t.sequence(),
        task: t.task().clone(),
        action: a,
        work: Work::Command(command),
        script: None,
    }
}

pub fn canonical_hash(v: &impl serde::Serialize) -> Digest {
    let mut value = serde_json::to_value(v).unwrap();
    value.sort_all_objects();
    hash_bytes(&serde_json::to_vec(&value).unwrap())
}
