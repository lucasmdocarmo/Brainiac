//! CLI plumbing for explicit local operations. Host authority is never read from
//! a project by an executor; policy check is a diagnostic simulation.
use crate::{
    artifact_store::{Result, Store},
    bounded_fs, candidate, checks, evidence, executor,
    journal::{Journal, now_ms},
    patch, policy,
    protocol::records::*,
    reasoning, skills, toolchain, verification,
    workspace::Manager,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    path::{Path, PathBuf},
};
fn file(path: &Path) -> Result<Vec<u8>> {
    let root = bounded_fs::directory(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )
    .map_err(|_| "input_unreadable")?;
    let name = path.file_name().ok_or("input_unreadable")?;
    let f =
        bounded_fs::open_relative(&root, Path::new(name), false).map_err(|_| "input_unreadable")?;
    bounded_fs::bytes(&f, 65536).map_err(|_| "input_limit")
}
fn decode<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = file(path)?;
    crate::protocol::check_depth(&bytes).map_err(|_| "input_limit")?;
    serde_json::from_slice(&bytes).map_err(|_| "invalid_document")
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Simulation {
    grant: GrantId,
    revision: u64,
    expires_at_ms: u64,
    revoked: bool,
    host: policy::Scope,
    project: policy::Scope,
    run: policy::Scope,
    backend: policy::Scope,
    snapshot: Digest,
    configuration: Digest,
    run_id: RunId,
    now_ms: u64,
}
fn argument<'a>(args: &mut BTreeMap<&str, &'a Path>, name: &str) -> Result<&'a Path> {
    args.remove(name).ok_or("invalid_arguments")
}
fn text<'a>(args: &mut BTreeMap<&str, &'a Path>, name: &str) -> Result<&'a str> {
    argument(args, name)?.to_str().ok_or("invalid_arguments")
}
pub fn command(args: &[&OsStr]) -> Option<Result<Value>> {
    let [cmd, op, rest @ ..] = args else {
        return None;
    };
    let (cmd, op) = (cmd.to_str()?, op.to_str()?);
    if rest.is_empty() {
        let schema = match (cmd, op) {
            ("context", "schema") => Some(schemars::schema_for!(crate::context::Input)),
            ("provider", "http-schema") => {
                Some(schemars::schema_for!(crate::provider::direct::Options))
            }
            ("provider", "live-schema") => Some(schemars::schema_for!(
                crate::provider::direct::live::LiveConfig
            )),
            ("provider", "egress-schema") => {
                Some(schemars::schema_for!(crate::provider::security::Config))
            }
            ("provider", "budget-schema") => {
                Some(schemars::schema_for!(crate::provider::budget::Config))
            }
            ("provider", "schema") => Some(schemars::schema_for!(crate::provider::Fixture)),
            ("provider", "route-schema") => Some(schemars::schema_for!(crate::provider::Route)),
            ("workflow", "review-schema") => Some(schemars::schema_for!(crate::review::Draft)),
            ("plan", "input-schema") => Some(schemars::schema_for!(crate::task_plan::Input)),
            ("plan", "draft-schema") => Some(schemars::schema_for!(crate::task_plan::Draft)),
            ("plan", "schema") => Some(schemars::schema_for!(crate::task_plan::planner::Plan)),
            ("spec", "input-schema") => Some(schemars::schema_for!(crate::feature_spec::Input)),
            ("spec", "draft-schema") => Some(schemars::schema_for!(crate::feature_spec::Draft)),
            ("spec", "schema") => Some(schemars::schema_for!(
                crate::feature_spec::planner::FeatureSpec
            )),
            ("verify", "schema") => Some(schemars::schema_for!(verification::Profile)),
            ("verify", "request-schema") => Some(schemars::schema_for!(verification::Request)),
            ("skill", "selection-schema") => Some(schemars::schema_for!(skills::selection::Config)),
            ("skill", "request-schema") => Some(schemars::schema_for!(skills::selection::Request)),
            _ => None,
        };
        if let Some(schema) = schema {
            return Some(Ok(json!(schema)));
        }
    }
    if (cmd, op) == ("skill", "schema") && rest.is_empty() {
        return Some(Ok(json!(skills::schema())));
    }
    if cmd == "script" && rest.is_empty() {
        if op == "schema" {
            return Some(Ok(json!(reasoning::script_schema())));
        }
        if op == "request-schema" {
            return Some(Ok(json!(reasoning::request_schema())));
        }
    }
    if (cmd, op) == ("check", "options-schema") && rest.is_empty() {
        return Some(Ok(json!(schemars::schema_for!(checks::Options))));
    }
    if op == "schema" && rest.is_empty() {
        if cmd == "check" {
            return Some(Ok(json!(schemars::schema_for!(checks::Check))));
        }
        if cmd == "toolchain" {
            return Some(Ok(json!(schemars::schema_for!(toolchain::Toolchain))));
        }
        if cmd == "patch" {
            return Some(Ok(json!(schemars::schema_for!(patch::Patch))));
        }
        if cmd == "command" {
            return Some(Ok(json!(schemars::schema_for!(executor::CommandSpec))));
        }
    }
    if !matches!(
        cmd,
        "policy"
            | "workspace"
            | "evidence"
            | "journal"
            | "skill"
            | "candidate"
            | "patch"
            | "command"
            | "script"
            | "check"
            | "toolchain"
            | "verify"
            | "spec"
            | "plan"
            | "workflow"
            | "provider"
            | "context"
    ) {
        return None;
    }
    Some((|| {
        let mut args = BTreeMap::new();
        for pair in rest.chunks(2) {
            let [k, v] = pair else {
                return Err("invalid_arguments");
            };
            if args
                .insert(k.to_str().ok_or("invalid_arguments")?, Path::new(v))
                .is_some()
            {
                return Err("invalid_arguments");
            }
        }
        let redactions = if (cmd, op) == ("evidence", "record") {
            args.remove("--redactions")
        } else {
            None
        };
        let decision_store = if (cmd, op) == ("policy", "check") {
            args.remove("--store")
        } else {
            None
        };
        // Validate all arguments before any mutation.
        let expected: &[&str] = match (cmd, op) {
            ("context", "select") => &["--root", "--run", "--store", "--file", "--grant"],
            ("provider", "budget-status") => &["--root", "--run", "--config"],
            ("provider", "egress-check" | "smoke") => &["--file"],
            ("provider", "live") => &["--file", "--request"],
            ("provider", "wire-replay") => &["--file", "--request", "--route", "--config"],
            ("provider", "replay") => &[
                "--root",
                "--run",
                "--config",
                "--file",
                "--request",
                "--role",
            ],
            ("provider", "normalize") => &["--file", "--request", "--route"],
            ("workflow", "disposition-digest") => &["--file"],
            ("workflow", "start") => &["--root", "--run", "--journal", "--store", "--plan"],
            (
                "workflow",
                "status" | "next" | "diagnose" | "review-prepare" | "complete" | "export",
            ) => &["--root", "--run", "--journal", "--store"],
            ("workflow", "step" | "review" | "review-dispose") => &[
                "--root",
                "--run",
                "--journal",
                "--store",
                "--file",
                "--grant",
            ],
            ("workflow", "retry" | "repair" | "cancel") => {
                &["--root", "--run", "--journal", "--store", "--file"]
            }
            ("policy", "check") => &["--request", "--context"],
            ("plan", "prepare") | ("spec", "prepare") => &["--root", "--run", "--store", "--file"],
            ("plan", "generate") | ("spec", "plan") => &[
                "--root", "--run", "--store", "--file", "--bundle", "--script",
            ],
            ("verify", "evaluate") => &["--root", "--run", "--store", "--journal", "--file"],
            ("skill", "select") => &["--root", "--run", "--store", "--file"],
            ("skill", "verify-lock") => &["--root", "--run", "--store", "--file", "--id"],
            ("toolchain", "inspect") => &["--executable"],
            ("check", "inspect") => &["--root", "--run", "--adapter"],
            ("check", "plan") => &["--root", "--run", "--file", "--toolchain"],
            ("script", "check" | "request-digest") => &["--bundle", "--file"],
            ("script", "replay") => &["--bundle", "--file", "--requests"],
            ("candidate", "inspect") => &["--root", "--run"],
            ("patch", "preview") => &["--root", "--run", "--file"],
            ("patch", "apply") | ("command", "run") | ("check", "run") => &[
                "--root",
                "--run",
                "--journal",
                "--file",
                "--request",
                "--grant",
                "--attempt",
            ],
            ("patch", "reconcile") => &["--root", "--run", "--journal", "--attempt"],
            ("journal", "recover") => &["--root"],
            ("skill", "check") => &["--bundle", "--file"],
            ("workspace", "create") => &["--root", "--run", "--store", "--snapshot"],
            ("workspace", "cleanup") => &["--root", "--run"],
            ("evidence", "record") => &["--store", "--metadata"],
            ("evidence", "verify") => &["--store", "--id", "--binding"],
            _ => return Err("invalid_arguments"),
        };
        if args.len() != expected.len() || expected.iter().any(|k| !args.contains_key(k)) {
            return Err("invalid_arguments");
        }
        match (cmd, op) {
            ("provider", "live" | "smoke") => {
                use crate::provider::direct::live;
                let config_path = argument(&mut args, "--file")?;
                let config = live::LiveConfig::read(&file(config_path)?)?;
                let request = if op == "smoke" {
                    config.validate_paths(config_path, None)?;
                    live::smoke_request(&config)?
                } else {
                    let request_path = argument(&mut args, "--request")?;
                    config.validate_paths(config_path, Some(request_path))?;
                    reasoning::Request::read(file(request_path)?.as_slice())?
                };
                live::run(config, request, op == "smoke")
            }
            ("provider", "wire-replay") => {
                let path = argument(&mut args, "--file")?;
                let parent = bounded_fs::directory(
                    path.parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new(".")),
                )
                .map_err(|_| "input_unreadable")?;
                let wire = bounded_fs::open_relative(
                    &parent,
                    Path::new(path.file_name().ok_or("input_unreadable")?),
                    false,
                )
                .map_err(|_| "input_unreadable")?;
                let bytes = bounded_fs::bytes(&wire, 1048576).map_err(|_| "input_limit")?;
                let request =
                    reasoning::Request::read(file(argument(&mut args, "--request")?)?.as_slice())?;
                let route: crate::provider::Route = decode(argument(&mut args, "--route")?)?;
                let options: crate::provider::direct::Options =
                    decode(argument(&mut args, "--config")?)?;
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let control = crate::control::Control {
                    cancel: &cancel,
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(5),
                };
                Ok(json!(crate::provider::direct::replay(
                    &bytes, &request, &route, &options, &control
                )?))
            }
            ("provider", "egress-check") => {
                let config = crate::provider::security::Config::read(&file(argument(
                    &mut args, "--file",
                )?)?)?;
                Ok(
                    json!({"schema":crate::provider::security::VERSION,"valid":true,"mode":config.mode,"destinations":config.destinations.len(),"maxRequestBytes":config.max_request_bytes,"credentialsResolved":false,"dispatched":false}),
                )
            }
            ("context", "select") => {
                let root = argument(&mut args, "--root")?
                    .canonicalize()
                    .map_err(|_| "invalid_workspace_root")?;
                let lease = Manager::open(&root)?.claim(text(&mut args, "--run")?)?;
                let store_path = argument(&mut args, "--store")?
                    .canonicalize()
                    .map_err(|_| "invalid_store")?;
                if store_path.starts_with(&root)
                    || root.starts_with(&store_path)
                    || store_path.starts_with(&lease.record.project)
                    || lease.record.project.starts_with(&store_path)
                {
                    return Err("overlapping_context_store");
                }
                let outside = |p: &Path| -> Result<PathBuf> {
                    let p = p.canonicalize().map_err(|_| "input_unreadable")?;
                    if p.starts_with(&root) || p.starts_with(&lease.record.project) {
                        return Err("untrusted_context_input");
                    }
                    Ok(p)
                };
                let input =
                    crate::context::Input::read(&file(&outside(argument(&mut args, "--file")?)?)?)?;
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields, rename_all = "camelCase")]
                struct Grant {
                    request: Digest,
                    sources: Vec<String>,
                    artifacts: Vec<Digest>,
                    expires_ms: u64,
                }
                let grant: Grant = decode(&outside(argument(&mut args, "--grant")?)?)?;
                if grant.request.as_str() != input.digest()? {
                    return Err("context_scope_mismatch");
                }
                let scope = crate::context::Scope::allow(
                    &input,
                    grant.sources,
                    grant.artifacts,
                    grant.expires_ms,
                )?;
                let store = Store::open(&store_path)?;
                let selection = crate::context::select(&store, &lease, &input, &scope)?;
                Ok(json!({"id":selection.save(&store)?,"manifest":selection.report()?}))
            }
            ("provider", "budget-status" | "replay") => {
                use crate::reasoning::Backend;
                let root = argument(&mut args, "--root")?
                    .canonicalize()
                    .map_err(|_| "invalid_budget_root")?;
                let config = crate::provider::budget::Config::read(&file(argument(
                    &mut args, "--config",
                )?)?)?;
                let run = RunId::try_from(text(&mut args, "--run")?.to_owned())
                    .map_err(|_| "invalid_run")?;
                let ledger = crate::provider::budget::Ledger::open(&root, run, config)?;
                if op == "budget-status" {
                    return ledger.report();
                }
                let transport =
                    crate::provider::Fixture::read(&file(argument(&mut args, "--file")?)?)?;
                let request =
                    reasoning::Request::read(file(argument(&mut args, "--request")?)?.as_slice())?;
                let role = text(&mut args, "--role")?.to_owned();
                let mut backend = crate::provider::budget::Backend {
                    transport,
                    ledger,
                    role,
                };
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let control = crate::control::Control {
                    cancel: &cancel,
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(60),
                };
                let result = backend.generate(&request, &control);
                let reply = result
                    .as_ref()
                    .ok()
                    .map(|bytes| reasoning::decode_reply(bytes, &request))
                    .transpose()?;
                Ok(
                    json!({"schema":"brainiac-provider-replay/v1","success":result.is_ok(),"reply":reply,"diagnostic":result.err(),"budget":backend.ledger.report()?}),
                )
            }
            ("provider", "normalize") => {
                let mut fixture =
                    crate::provider::Fixture::read(&file(argument(&mut args, "--file")?)?)?;
                let request =
                    reasoning::Request::read(file(argument(&mut args, "--request")?)?.as_slice())?;
                let route: crate::provider::Route = decode(argument(&mut args, "--route")?)?;
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let control = crate::control::Control {
                    cancel: &cancel,
                    deadline: std::time::Instant::now() + std::time::Duration::from_secs(5),
                };
                Ok(json!(crate::provider::receive(
                    &mut fixture,
                    &request,
                    &route,
                    65536,
                    &control
                )?))
            }
            ("workflow", "disposition-digest") => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Input {
                    receipt: Digest,
                    dispositions: Vec<crate::review::Disposition>,
                }
                let input: Input = decode(argument(&mut args, "--file")?)?;
                Ok(
                    json!({"schema":"brainiac-review-disposition-digest/v1","digest":crate::review::disposition_digest(input.receipt.as_str(),&input.dispositions)}),
                )
            }
            ("workflow", _) => workflow_local(op, &mut args),
            ("plan", "prepare" | "generate") | ("spec", "prepare" | "plan") => {
                let root = argument(&mut args, "--root")?
                    .canonicalize()
                    .map_err(|_| "invalid_workspace_root")?;
                let lease = Manager::open(&root)?.claim(text(&mut args, "--run")?)?;
                let store_path = argument(&mut args, "--store")?
                    .canonicalize()
                    .map_err(|_| "invalid_store_root")?;
                if store_path.starts_with(&root)
                    || root.starts_with(&store_path)
                    || store_path.starts_with(&lease.record.project)
                    || lease.record.project.starts_with(&store_path)
                {
                    return Err("overlapping_governance_store");
                }
                let input_path = argument(&mut args, "--file")?
                    .canonicalize()
                    .map_err(|_| "input_unreadable")?;
                if input_path.starts_with(&root) || input_path.starts_with(&lease.record.project) {
                    return Err("untrusted_feature_input");
                }
                let store = Store::open(&store_path)?;
                if cmd == "plan" {
                    let input = crate::task_plan::Input::read(&file(&input_path)?)?;
                    if op == "prepare" {
                        return crate::task_plan::planner::prepare(&store, &lease, &input)
                            .map(|v| json!(v));
                    }
                    let bundle = argument(&mut args, "--bundle")?;
                    let script = text(&mut args, "--script")?;
                    let mut script =
                        reasoning::Scripted::read(reasoning::bundle_file(bundle, script)?)?;
                    return crate::task_plan::planner::generate(
                        &store,
                        &lease,
                        &input,
                        &mut script,
                    )
                    .map(|v| json!(v));
                }
                let input = crate::feature_spec::Input::read(&file(&input_path)?)?;
                if op == "prepare" {
                    return crate::feature_spec::planner::prepare(&store, &lease, &input)
                        .map(|v| json!(v));
                }
                let bundle = argument(&mut args, "--bundle")?;
                let script = text(&mut args, "--script")?;
                let mut script =
                    reasoning::Scripted::read(reasoning::bundle_file(bundle, script)?)?;
                crate::feature_spec::planner::plan(&store, &lease, &input, &mut script)
                    .map(|v| json!(v))
            }
            ("verify", "evaluate") | ("skill", "select" | "verify-lock") => {
                let root = argument(&mut args, "--root")?
                    .canonicalize()
                    .map_err(|_| "invalid_workspace_root")?;
                let lease = Manager::open(&root)?.claim(text(&mut args, "--run")?)?;
                let store_path = argument(&mut args, "--store")?
                    .canonicalize()
                    .map_err(|_| "invalid_store_root")?;
                if store_path.starts_with(&root)
                    || root.starts_with(&store_path)
                    || store_path.starts_with(&lease.record.project)
                    || lease.record.project.starts_with(&store_path)
                {
                    return Err("overlapping_governance_store");
                }
                let store = Store::open(&store_path)?;
                let input_path = argument(&mut args, "--file")?
                    .canonicalize()
                    .map_err(|_| "input_unreadable")?;
                if input_path.starts_with(&root) || input_path.starts_with(&lease.record.project) {
                    return Err("untrusted_governance_request");
                }
                let bytes = file(&input_path)?;
                if cmd == "skill" {
                    let request = skills::selection::Request::read(&bytes)?;
                    return if op == "select" {
                        skills::selection::select(&store, &lease, &request)
                    } else {
                        skills::selection::verify(
                            &store,
                            &lease,
                            &request,
                            text(&mut args, "--id")?,
                        )
                    }
                    .map(|v| json!(v));
                }
                let path = argument(&mut args, "--journal")?
                    .canonicalize()
                    .map_err(|_| "invalid_journal_root")?;
                if path.starts_with(&root)
                    || root.starts_with(&path)
                    || path.starts_with(&lease.record.project)
                    || lease.record.project.starts_with(&path)
                    || input_path.starts_with(&path)
                {
                    return Err("overlapping_executor_state");
                }
                verification::evaluate(
                    &store,
                    &lease,
                    &Journal::open(&path)?,
                    &verification::Request::read(&bytes)?,
                )
                .map(|v| json!(v))
            }
            ("toolchain", "inspect") => Ok(json!(toolchain::Tool::inspect(argument(
                &mut args,
                "--executable"
            )?)?)),
            ("check", "inspect" | "plan") => {
                let manager = Manager::open(argument(&mut args, "--root")?)?;
                let lease = manager.claim(text(&mut args, "--run")?)?;
                if op == "inspect" {
                    let adapter = match text(&mut args, "--adapter")? {
                        "cargo" => checks::Adapter::Cargo,
                        "cmake-ctest" => checks::Adapter::CmakeCtest,
                        _ => return Err("unsupported_check"),
                    };
                    return checks::inspect(&lease, adapter);
                }
                let options = checks::Options::read(&file(argument(&mut args, "--file")?)?)?;
                let toolchain = decode(argument(&mut args, "--toolchain")?)?;
                let check = checks::plan(&lease, &options, toolchain)?;
                let request = check.action(options.action, options.task);
                Ok(json!({"check":check,"request":request,"actionDigest":policy::hash(&request)}))
            }
            ("script", op) => {
                let root = argument(&mut args, "--bundle")?;
                let file = reasoning::bundle_file(root, text(&mut args, "--file")?)?;
                if op == "request-digest" {
                    return Ok(
                        json!({"schema":"brainiac-reasoning-request-digest/v1","request":reasoning::Request::read(file)?.digest()?}),
                    );
                }
                let mut script = reasoning::Scripted::read(file)?;
                if op == "check" {
                    return Ok(
                        json!({"schema":"brainiac-script-check/v1","mode":"proposal-only","script":script.identity(),"name":script.name(),"steps":script.remaining()}),
                    );
                }
                let requests = reasoning::read_requests(reasoning::bundle_file(
                    root,
                    text(&mut args, "--requests")?,
                )?)?;
                if requests.len() != script.remaining() {
                    return Err("reasoning_turn_count_mismatch");
                }
                let turns = requests
                    .iter()
                    .map(|r| script.next(r))
                    .collect::<Result<Vec<_>>>()?;
                let invalid = turns
                    .iter()
                    .any(|t| matches!(t.outcome, reasoning::Outcome::InvalidOutput { .. }));
                Ok(
                    json!({"schema":"brainiac-script-replay/v1","mode":"proposal-only",
                    "script":script.identity(),"exhausted":script.remaining()==0,"invalidOutput":invalid,"turns":turns}),
                )
            }
            ("patch", "preview") => {
                let manager = Manager::open(argument(&mut args, "--root")?)?;
                let lease = manager.claim(text(&mut args, "--run")?)?;
                patch::preview(
                    &lease,
                    &patch::Patch::read(&file(argument(&mut args, "--file")?)?)?,
                )
            }
            ("candidate", "inspect") => {
                let manager = Manager::open(argument(&mut args, "--root")?)?;
                let lease = manager.claim(text(&mut args, "--run")?)?;
                let tree = candidate::read(&lease)?;
                Ok(
                    json!({"schema":"brainiac-candidate/v1","candidate":tree.digest(),"configuration":lease.record.configuration,"files":tree.files,"patchTool":patch::tool_digest()}),
                )
            }
            ("patch", "apply") | ("command", "run") | ("check", "run") | ("patch", "reconcile") => {
                execute_local(cmd, op, &mut args)
            }
            ("journal", "recover") => Journal::open(argument(&mut args, "--root")?)?.report(),
            ("skill", "check") => {
                let bundle = argument(&mut args, "--bundle")?;
                let file = text(&mut args, "--file")?;
                skills::validate(bundle, file)
                    .map(|v| json!(v))
                    .map_err(|e| e.code)
            }
            ("policy", "check") => {
                let request = decode(argument(&mut args, "--request")?)?;
                let s: Simulation = decode(argument(&mut args, "--context")?)?;
                let host = policy::HostAuthority {
                    id: s.grant,
                    revision: s.revision,
                    expires_at_ms: s.expires_at_ms,
                    revoked: s.revoked,
                    scope: s.host,
                };
                let context = policy::Context {
                    host: &host,
                    project: &s.project,
                    run: &s.run,
                    backend: &s.backend,
                    snapshot: &s.snapshot,
                    configuration: &s.configuration,
                    run_id: &s.run_id,
                };
                let decision = policy::evaluate(&request, &context, None, s.now_ms);
                let evidence = match decision_store {
                    Some(path) => Some(evidence::record_decision(
                        &Store::open(path)?,
                        &request,
                        &decision,
                        AttemptId::try_from("attempt:policy-check".to_owned()).expect("fixed ID"),
                    )?),
                    None => None,
                };
                Ok(json!({"mode":"diagnostic-only","decision":decision,"evidence":evidence}))
            }
            ("workspace", op) => {
                let root = PathBuf::from(argument(&mut args, "--root")?);
                let run = text(&mut args, "--run")?;
                let manager = Manager::open(&root)?;
                let record = if op == "create" {
                    let store = Store::open(argument(&mut args, "--store")?)?;
                    manager.create(run, &store, text(&mut args, "--snapshot")?)?
                } else {
                    manager.cleanup(run)?
                };
                Ok(json!(record))
            }
            ("evidence", "record") => {
                let store = Store::open(argument(&mut args, "--store")?)?;
                let m: evidence::Metadata = decode(argument(&mut args, "--metadata")?)?;
                let secrets: Vec<String> = match redactions {
                    Some(path) => decode(path)?,
                    None => Vec::new(),
                };
                let secrets: Vec<Vec<u8>> = secrets.into_iter().map(String::into_bytes).collect();
                let id = evidence::record(&store, m, std::io::stdin().lock(), &secrets)?;
                Ok(json!({"schema":"brainiac-evidence-receipt/v1","id":id}))
            }
            ("evidence", "verify") => {
                let store = Store::open(argument(&mut args, "--store")?)?;
                let binding = decode(argument(&mut args, "--binding")?)?;
                let m = evidence::verify(&store, text(&mut args, "--id")?, &binding)?;
                Ok(json!({"manifest":m,"usableAsPass":m.usable_as_pass()}))
            }
            _ => Err("invalid_arguments"),
        }
    })())
}

// An explicit operator-owned input, separate from diagnostic Simulation.
// The exact resolved action is bound by digest; project files cannot expand it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OperatorGrant {
    grant: GrantId,
    revision: u64,
    expires_at_ms: u64,
    revoked: bool,
    host: policy::Scope,
    project: policy::Scope,
    run: policy::Scope,
    backend: policy::Scope,
    snapshot: Digest,
    configuration: Digest,
    run_id: RunId,
    action_digest: Digest,
    redactions: Vec<String>,
    reviewed_command: bool,
}

fn execute_local(cmd: &str, op: &str, args: &mut BTreeMap<&str, &Path>) -> Result<Value> {
    let root = argument(args, "--root")?
        .canonicalize()
        .map_err(|_| "invalid_workspace_root")?;
    let manager = Manager::open(&root)?;
    let lease = manager.claim(text(args, "--run")?)?;
    let journal_path = argument(args, "--journal")?
        .canonicalize()
        .map_err(|_| "invalid_journal_root")?;
    for boundary in [&root, &lease.record.project] {
        if journal_path.starts_with(boundary) || boundary.starts_with(&journal_path) {
            return Err("overlapping_executor_state");
        }
    }
    let id =
        AttemptId::try_from(text(args, "--attempt")?.to_owned()).map_err(|_| "invalid_attempt")?;
    if op == "reconcile" {
        return patch::reconcile(&mut Journal::open(&journal_path)?, &lease, &id, now_ms()?);
    }
    let grant_path = argument(args, "--grant")?
        .canonicalize()
        .map_err(|_| "invalid_operator_grant")?;
    if grant_path.starts_with(&root)
        || grant_path.starts_with(&lease.record.project)
        || grant_path.starts_with(&journal_path)
    {
        return Err("untrusted_grant_location");
    }
    let grant: OperatorGrant = decode(&grant_path)?;
    let action: policy::ResolvedAction = decode(argument(args, "--request")?)?;
    if policy::hash(&action) != grant.action_digest.as_str() {
        return Err("operator_action_mismatch");
    }
    let spec = file(argument(args, "--file")?)?;
    let host = policy::HostAuthority {
        id: grant.grant,
        revision: grant.revision,
        expires_at_ms: grant.expires_at_ms,
        revoked: grant.revoked,
        scope: grant.host,
    };
    let context = policy::Context {
        host: &host,
        project: &grant.project,
        run: &grant.run,
        backend: &grant.backend,
        snapshot: &grant.snapshot,
        configuration: &grant.configuration,
        run_id: &grant.run_id,
    };
    let admission = crate::journal::Admission {
        context: &context,
        approval: None,
        now_ms: now_ms()?,
    };
    let mut journal = Journal::open(&journal_path)?;
    if cmd == "patch" {
        return patch::apply(
            &mut journal,
            &lease,
            id,
            &patch::Patch::read(&spec)?,
            &action,
            &admission,
        )
        .map(|v| json!(v));
    }
    if !grant.reviewed_command {
        return Err("command_review_required");
    }
    let secrets: Vec<Vec<u8>> = grant
        .redactions
        .into_iter()
        .map(String::into_bytes)
        .collect();
    #[cfg(target_os = "macos")]
    let _signals = executor::Signals::install();
    if cmd == "check" {
        return checks::run(
            &mut journal,
            &lease,
            id,
            checks::Execution {
                check: &checks::Check::read(&spec)?,
                action: &action,
            },
            &admission,
            &executor::Control {
                cancel: &executor::CLI_CANCEL,
                reviewed_action: &grant.action_digest,
                secrets: &secrets,
            },
        )
        .map(|v| json!(v));
    }
    executor::execute(
        &mut journal,
        &lease,
        id,
        &executor::CommandSpec::read(&spec)?,
        &action,
        &admission,
        &executor::Control {
            cancel: &executor::CLI_CANCEL,
            reviewed_action: &grant.action_digest,
            secrets: &secrets,
        },
    )
    .map(|v| json!(v))
}

fn workflow_local(op: &str, args: &mut BTreeMap<&str, &Path>) -> Result<Value> {
    let root = argument(args, "--root")?
        .canonicalize()
        .map_err(|_| "invalid_workspace_root")?;
    let journal_path = argument(args, "--journal")?
        .canonicalize()
        .map_err(|_| "invalid_journal_root")?;
    let store = argument(args, "--store")?;
    let mut supervisor =
        crate::supervisor::Supervisor::open(&root, text(args, "--run")?, &journal_path, store)?;
    if op == "start" {
        return supervisor.activate(text(args, "--plan")?);
    }
    if op == "complete" {
        return supervisor.completion();
    }
    if op == "export" {
        return supervisor.export();
    }
    if op == "status" {
        return supervisor.report();
    }
    if op == "diagnose" {
        return supervisor.diagnose();
    }
    if op == "review-prepare" {
        let r = supervisor.review_request()?;
        return Ok(json!({"requestDigest":r.digest()?,"request":r}));
    }
    if op == "next" {
        let ticket = supervisor.next()?;
        let request = supervisor.request(&ticket)?;
        return Ok(
            json!({"schema":"brainiac-workflow-next/v1","ticket":ticket,"requestDigest":request.digest()?,"request":request}),
        );
    }
    let outside = |p: &Path| -> Result<std::path::PathBuf> {
        let p = p.canonicalize().map_err(|_| "input_unreadable")?;
        if p.starts_with(&root)
            || p.starts_with(&journal_path)
            || p.starts_with(&supervisor.lease().record.project)
        {
            return Err("untrusted_workflow_input");
        }
        Ok(p)
    };
    let input = outside(argument(args, "--file")?)?;
    if matches!(op, "repair" | "cancel") {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Decision {
            sequence: u64,
            reason: String,
        }
        let d: Decision = decode(&input)?;
        return if op == "repair" {
            supervisor.repair(d.sequence, &d.reason)
        } else {
            supervisor.cancel(d.sequence, &d.reason)
        };
    }
    if matches!(op, "review" | "review-dispose") {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ReviewGrant {
            issuer: String,
            reviewer_session: String,
            implementer_session: String,
            request: Digest,
            expires_ms: u64,
            #[serde(default)]
            disposition: Option<Digest>,
        }
        let host = outside(argument(args, "--grant")?)?;
        let g: ReviewGrant = decode(&host)?;
        let a = crate::review::Authority::attest(
            g.issuer,
            g.reviewer_session,
            g.implementer_session,
            g.request,
            g.expires_ms,
        )?;
        let a = if let Some(binding) = g.disposition {
            a.authorize_dispositions(binding)
        } else {
            a
        };
        if op == "review-dispose" {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Dispositions {
                receipt: String,
                dispositions: Vec<crate::review::Disposition>,
            }
            let d: Dispositions = decode(&input)?;
            return supervisor.dispose_review(&a, &d.receipt, d.dispositions);
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct ReviewInput {
            script: String,
            timeout_ms: u64,
        }
        let r: ReviewInput = decode(&input)?;
        let mut script = reasoning::Scripted::read(r.script.as_bytes())?;
        if script.remaining() != 1 {
            return Err("workflow_script_turn_limit");
        }
        #[cfg(target_os = "macos")]
        let _signals = executor::Signals::install();
        return supervisor.review(&a, &mut script, &executor::CLI_CANCEL, r.timeout_ms);
    }
    if op == "retry" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Retry {
            sequence: u64,
            task: crate::protocol::records::TaskId,
            failure: crate::supervisor::Failure,
            reason: String,
        }
        let r: Retry = decode(&input)?;
        return supervisor.retry(&r.task, r.failure, &r.reason, r.sequence);
    }
    let grant_path = outside(argument(args, "--grant")?)?;
    let grant: OperatorGrant = decode(&grant_path)?;
    let packet = crate::supervisor::Packet::read(&file(&input)?)?;
    if policy::hash(&packet.action) != grant.action_digest.as_str() {
        return Err("operator_action_mismatch");
    }
    if matches!(
        packet.work,
        crate::supervisor::Work::Command(_) | crate::supervisor::Work::Check(_)
    ) && !grant.reviewed_command
    {
        return Err("command_review_required");
    }
    let host = policy::HostAuthority {
        id: grant.grant,
        revision: grant.revision,
        expires_at_ms: grant.expires_at_ms,
        revoked: grant.revoked,
        scope: grant.host,
    };
    let context = policy::Context {
        host: &host,
        project: &grant.project,
        run: &grant.run,
        backend: &grant.backend,
        snapshot: &grant.snapshot,
        configuration: &grant.configuration,
        run_id: &grant.run_id,
    };
    let admission = crate::journal::Admission {
        context: &context,
        approval: None,
        now_ms: now_ms()?,
    };
    let secrets: Vec<Vec<u8>> = grant
        .redactions
        .into_iter()
        .map(String::into_bytes)
        .collect();
    #[cfg(target_os = "macos")]
    let _signals = executor::Signals::install();
    let ticket = supervisor.next()?;
    supervisor.step(
        &ticket,
        &packet,
        &admission,
        &executor::Control {
            cancel: &executor::CLI_CANCEL,
            reviewed_action: &grant.action_digest,
            secrets: &secrets,
        },
    )
}
