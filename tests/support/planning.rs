#![allow(dead_code, unused_imports)]
use brainiac_core::{
    artifact_store::Store,
    candidate,
    feature_spec::{self, planner as spec},
    reasoning::{self, Scripted},
    skills::selection,
    snapshot,
    task_plan::{self, planner as plan},
    workspace::{Lease, Manager},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}
pub fn write(p: &Path, v: &Value) {
    fs::write(p, serde_json::to_vec(v).unwrap()).unwrap();
}
pub fn example(path: &str) -> Value {
    serde_json::from_slice(
        &fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples")
                .join(path),
        )
        .unwrap(),
    )
    .unwrap()
}
pub fn script(request: &reasoning::Request, body: Value) -> Scripted {
    Scripted::read(serde_json::to_vec(&json!({"apiVersion":"brainiac-script/v1","name":"planning-test","steps":[{"request":request.digest().unwrap(),"output":serde_json::to_string(&body).unwrap()}]})).unwrap().as_slice()).unwrap()
}
pub fn frame(d: Value) -> Value {
    json!({"schema":reasoning::REPLY_VERSION,"body":{"task_plan":d}})
}
pub fn draft() -> Value {
    example("task-plans/parser-draft.json")
}
pub struct Fixture {
    pub tmp: tempfile::TempDir,
    pub work: PathBuf,
    pub store: PathBuf,
    pub bundle: PathBuf,
    pub project: PathBuf,
}
impl Fixture {
    pub fn new(language: &str) -> Self {
        Self::new_with(language, |_, _| ())
    }
    pub fn new_with(language: &str, configure: impl FnOnce(&Path, &Path)) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("bundle");
        let project = tmp.path().join("project");
        let work = tmp.path().join("work");
        let store = tmp.path().join("store");
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        copy(&examples, &bundle);
        copy(&examples.join("targets").join(language), &project);
        git2::Repository::init(&project).unwrap();
        fs::create_dir(&work).unwrap();
        fs::create_dir(&store).unwrap();
        write(
            &bundle.join("policies/source.json"),
            &json!({"apiVersion":"brainiac-snapshot-policy/v1","include":["src","parser","Cargo.toml","Cargo.lock","rust-toolchain.toml","CMakeLists.txt","CMakePresets.json"],"exclude":[]}),
        );
        configure(&bundle, &project);
        let r = snapshot::capture(&snapshot::Inputs {
            project: &project,
            bundle: &bundle,
            blueprint: Path::new(&format!("blueprints/{language}-native-planning.json")),
            plan: Path::new("plans/feature.json"),
            policy: Path::new("policies/source.json"),
            store: &store,
        })
        .unwrap();
        Manager::open(&work)
            .unwrap()
            .create(
                "test",
                &Store::open(&store).unwrap(),
                json!(r)["id"].as_str().unwrap(),
            )
            .unwrap();
        Self {
            tmp,
            work,
            store,
            bundle,
            project,
        }
    }
    pub fn store(&self) -> Store {
        Store::open(&self.store).unwrap()
    }
    pub fn lease(&self) -> Lease {
        Manager::open(&self.work).unwrap().claim("test").unwrap()
    }
    pub fn specification(&self, l: &Lease, input: Value, draft: Value) -> String {
        let i = feature_spec::Input::read(&serde_json::to_vec(&input).unwrap()).unwrap();
        let p = spec::prepare(&self.store(), l, &i).unwrap();
        spec::plan(
            &self.store(),
            l,
            &i,
            &mut script(
                p.prepared.request(),
                json!({"schema":reasoning::REPLY_VERSION,"body":{"spec_draft":draft}}),
            ),
        )
        .unwrap()
        .id
    }
    pub fn input(&self, l: &Lease) -> task_plan::Input {
        let id = self.specification(
            l,
            example("specifications/parser-input.json"),
            example("specifications/parser-draft.json"),
        );
        let mut v = example("task-plans/parser-input.json");
        v["specification"] = json!(id);
        task_plan::Input::read(&serde_json::to_vec(&v).unwrap()).unwrap()
    }
    pub fn run(&self, l: &Lease, i: &task_plan::Input, d: Value) -> plan::Receipt {
        let p = plan::prepare(&self.store(), l, i).unwrap();
        plan::generate(
            &self.store(),
            l,
            i,
            &mut script(p.prepared.request(), frame(d)),
        )
        .unwrap()
    }
}
