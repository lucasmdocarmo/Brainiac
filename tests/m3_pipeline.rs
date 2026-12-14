#![cfg(unix)]
#[path = "support/workflow.rs"]
mod support;
use brainiac_core::{
    context,
    provider::{budget, *},
    supervisor::Supervisor,
};
use serde_json::json;
use std::{collections::BTreeMap, fs, sync::atomic::AtomicBool};
#[test]
fn context_routing_stream_and_supervisor_preserve_separate_execution_authority() {
    let (f, j, id) = support::setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let ticket = s.next().unwrap();
    let mut req = s.request(&ticket).unwrap();
    let input = context::Input {
        api_version: "brainiac-context-selection/v1".into(),
        run: req.run.clone(),
        task: req.task.clone(),
        candidate: req.candidate.clone(),
        configuration: req.configuration.clone(),
        max_bytes: 8000,
        max_items: 4,
        items: vec![context::Item {
            source: context::Source::File {
                path: "parser/src/lib.rs".into(),
            },
            reason: "Inspect the current parser before design".into(),
            required: true,
            max_bytes: 4096,
        }],
    };
    let scope =
        context::Scope::allow(&input, vec!["parser/src/lib.rs".into()], vec![], u64::MAX).unwrap();
    let selection = context::select(&f.store(), s.lease(), &input, &scope).unwrap();
    selection.attach(&mut req).unwrap();
    let packet = support::design(&s, "provider-design");
    let output = json!({"schema":"brainiac-protocol/v1","body":{"request":packet.action.proposal}})
        .to_string();
    let transport = Fixture {
        api_version: VERSION.into(),
        events: vec![
            Event::Start {
                request: req.digest().unwrap().as_str().into(),
                provider: "fixture".into(),
                model: "planner".into(),
            },
            Event::ToolStart {
                id: "design-call".into(),
                tool: Tool::Action,
            },
            Event::ToolDelta {
                id: "design-call".into(),
                delta: output,
            },
            Event::ToolEnd {
                id: "design-call".into(),
            },
            Event::End {
                reason: End::ToolCalls,
            },
        ],
    };
    let root = f.tmp.path().join("provider-ledger");
    fs::create_dir(&root).unwrap();
    let config = budget::Config {
        api_version: "brainiac-provider-budget/v1".into(),
        roles: BTreeMap::from([(
            "planner".into(),
            vec![Route {
                provider: "fixture".into(),
                model: "planner".into(),
                tools: vec![Tool::Action],
            }],
        )]),
        allow_fallback: false,
        limits: budget::Limits {
            max_turns: 2,
            max_requests: 2,
            max_concurrency: 1,
            wall_time_ms: 60000,
            request_time_ms: 3000,
            output_bytes: 8192,
            request_output_bytes: 4096,
            observed_tokens: None,
        },
    };
    let ledger = budget::Ledger::open(&root, req.run.clone(), config).unwrap();
    let mut backend = budget::Backend {
        transport,
        ledger,
        role: "planner".into(),
    };
    let result = s
        .reason_with_context(
            &ticket,
            &selection,
            &mut backend,
            &AtomicBool::new(false),
            3000,
        )
        .unwrap();
    assert_eq!(result["reply"]["proposal"]["id"], "action:provider-design");
    assert_eq!(
        result["workflow"]["state"]["progress"]["task:design"]["status"],
        "pending"
    );
    assert_eq!(
        result["workflow"]["state"]["lastTransition"]["request"],
        req.digest().unwrap().as_str()
    );
    assert_eq!(
        backend.ledger.report().unwrap()["entries"][0]["request"],
        req.digest().unwrap().as_str()
    );
    // Merely returning the action did not record the design. Host admission is still required.
    let packet = support::design(&s, "provider-design");
    support::run(&mut s, &packet, true).unwrap();
    assert_eq!(
        s.report().unwrap()["state"]["progress"]["task:design"]["status"],
        "waiting_authority"
    );
}
