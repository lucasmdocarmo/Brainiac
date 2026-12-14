#![allow(dead_code)]
use brainiac_core::{
    artifact_store::Store,
    authority::Effect,
    candidate,
    journal::{Admission, Journal},
    patch::{Change, Patch},
    policy::*,
    protocol::records::*,
    snapshot,
    workspace::{Lease, Manager},
};
use sha2::{Digest as _, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn digest(bytes: &[u8]) -> Digest {
    Digest::try_from(format!("{:x}", Sha256::digest(bytes))).unwrap()
}
pub fn hash(v: &impl serde::Serialize) -> Digest {
    let mut v = serde_json::to_value(v).unwrap();
    v.sort_all_objects();
    digest(&serde_json::to_vec(&v).unwrap())
}
pub struct Fixture {
    pub tmp: tempfile::TempDir,
    pub project: PathBuf,
    pub work: PathBuf,
    pub state: PathBuf,
}
impl Fixture {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        let work = tmp.path().join("work");
        let state = tmp.path().join("journal");
        let store = tmp.path().join("store");
        for p in [&project, &work, &state, &store] {
            fs::create_dir(p).unwrap();
        }
        fs::create_dir(project.join("src")).unwrap();
        fs::write(project.join("src/main.rs"), "original\n").unwrap();
        fs::write(project.join("src/old.rs"), "delete me\n").unwrap();
        git2::Repository::init(&project).unwrap();
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let receipt = snapshot::capture(&snapshot::Inputs {
            project: &project,
            bundle: &bundle,
            blueprint: Path::new("blueprints/rust-feature.json"),
            plan: Path::new("plans/feature.json"),
            policy: Path::new("policies/source.json"),
            store: &store,
        })
        .unwrap();
        let value = serde_json::to_value(receipt).unwrap();
        Manager::open(&work)
            .unwrap()
            .create(
                "test",
                &Store::open(&store).unwrap(),
                value["id"].as_str().unwrap(),
            )
            .unwrap();
        Self {
            tmp,
            project,
            work,
            state,
        }
    }
    pub fn lease(&self) -> Lease {
        Manager::open(&self.work).unwrap().claim("test").unwrap()
    }
}
pub fn scope() -> Scope {
    Scope {
        effects: vec![
            Effect::ReadSource,
            Effect::PatchSource,
            Effect::ExecuteProcess,
        ],
        resources: vec![
            Resource {
                area: Area::SourceRead,
                name: "src".into(),
            },
            Resource {
                area: Area::SourcePatch,
                name: "src".into(),
            },
            Resource {
                area: Area::BuildWrite,
                name: "out".into(),
            },
            Resource {
                area: Area::ScratchWrite,
                name: "tmp".into(),
            },
        ],
        max_timeout_ms: 5000,
        approval_required: false,
        isolation: vec![
            Isolation::Filesystem,
            Isolation::Network,
            Isolation::ProcessTree,
        ],
    }
}
pub fn host() -> HostAuthority {
    HostAuthority {
        id: GrantId::try_from("grant:operator".to_owned()).unwrap(),
        revision: 1,
        expires_at_ms: u64::MAX,
        revoked: false,
        scope: scope(),
    }
}
#[allow(clippy::too_many_arguments)]
pub fn action(
    lease: &Lease,
    name: &str,
    operation: Operation,
    artifact: Digest,
    tool: Digest,
    resources: Vec<Resource>,
    effects: Vec<Effect>,
    timeout_ms: u64,
) -> ResolvedAction {
    ResolvedAction {
        proposal: ActionProposal {
            id: ActionId::try_from(format!("action:{name}")).unwrap(),
            task: TaskId::try_from("task:feature".to_owned()).unwrap(),
            run: RunId::try_from("run:test".to_owned()).unwrap(),
            snapshot: Digest::try_from(candidate::read(lease).unwrap().digest()).unwrap(),
            operation,
            effects,
        },
        configuration: Digest::try_from(lease.record.configuration.clone()).unwrap(),
        tool,
        artifact,
        resources,
        timeout_ms,
        environment: "local".into(),
    }
}
pub fn patch(lease: &Lease) -> Patch {
    Patch {
        api_version: "brainiac-patch/v1".into(),
        base: Digest::try_from(candidate::read(lease).unwrap().digest()).unwrap(),
        changes: vec![
            Change {
                path: "src/main.rs".into(),
                before: Some(digest(b"original\n")),
                after: Some("changed\n".into()),
                executable: false,
            },
            Change {
                path: "src/new.rs".into(),
                before: None,
                after: Some("new\n".into()),
                executable: true,
            },
            Change {
                path: "src/old.rs".into(),
                before: Some(digest(b"delete me\n")),
                after: None,
                executable: false,
            },
        ],
    }
}
pub fn patch_action(lease: &Lease, p: &Patch) -> ResolvedAction {
    let resources = p
        .changes
        .iter()
        .flat_map(|c| {
            [
                Resource {
                    area: Area::SourceRead,
                    name: c.path.clone(),
                },
                Resource {
                    area: Area::SourcePatch,
                    name: c.path.clone(),
                },
            ]
        })
        .collect();
    action(
        lease,
        "patch",
        Operation::Patch { diff: p.digest() },
        p.digest(),
        brainiac_core::patch::tool_digest(),
        resources,
        vec![Effect::ReadSource, Effect::PatchSource],
        1000,
    )
}
pub fn admitted<T>(
    a: &ResolvedAction,
    h: &HostAuthority,
    f: impl FnOnce(&Admission<'_>) -> T,
) -> T {
    let s = scope();
    let context = Context {
        host: h,
        project: &s,
        run: &s,
        backend: &s,
        snapshot: &a.proposal.snapshot,
        configuration: &a.configuration,
        run_id: &a.proposal.run,
    };
    f(&Admission {
        context: &context,
        approval: None,
        now_ms: 1,
    })
}
pub fn attempt() -> AttemptId {
    AttemptId::try_from("attempt:one".to_owned()).unwrap()
}
pub fn apply(
    f: &Fixture,
    p: &Patch,
    lease: &Lease,
) -> Result<brainiac_core::patch::Applied, &'static str> {
    let a = patch_action(lease, p);
    let mut j = Journal::open(&f.state).unwrap();
    admitted(&a, &host(), |ad| {
        brainiac_core::patch::apply(&mut j, lease, attempt(), p, &a, ad)
    })
}
