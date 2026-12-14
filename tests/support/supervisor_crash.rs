use super::*;
#[path = "workflow.rs"]
mod support;
use std::{
    fs,
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn hook(point: &str) {
    if std::env::var("BRAINIAC_WF_POINT").unwrap() == "cancel-intent" && point == "effect" {
        CANCEL.store(true, std::sync::atomic::Ordering::Release);
    }
    if std::env::var("BRAINIAC_WF_POINT").unwrap() == point {
        fs::write(std::env::var_os("BRAINIAC_WF_READY").unwrap(), point).unwrap();
        let _ = std::io::stdin().read(&mut [0]);
        panic!("parent must kill fixture");
    }
}
#[test]
#[ignore = "subprocess fixture driven by supervisor crash tests"]
fn child() {
    let root = std::env::var_os("BRAINIAC_WF_ROOT").unwrap();
    let root = Path::new(&root);
    let mut s = Supervisor::open(
        &root.join("work"),
        "test",
        &root.join("journal"),
        &root.join("store"),
    )
    .unwrap();
    let point = std::env::var("BRAINIAC_WF_POINT").unwrap();
    if point == "process" {
        let p = support::sleep_packet(&s, "surviving");
        support::run(&mut s, &p, false).unwrap();
    } else {
        CHECKPOINT.with(|v| v.set(Some(hook)));
        let p = support::design(&s, "crash-design");
        if point == "reasoning-intent" {
            let t = s.next().unwrap();
            let r = s.request(&t).unwrap();
            let mut script = support::fixture::script(
                &r,
                json!({"schema":"brainiac-protocol/v1","body":{"request":p.action.proposal}}),
            );
            s.reason(&t, &mut script, &CANCEL, 1000).unwrap();
        } else {
            support::run_with_cancel(&mut s, &p, false, &CANCEL).unwrap();
        }
    }
}
fn spawn(root: &Path, point: &str) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "supervisor::tests::child"])
        .env("BRAINIAC_WF_ROOT", root)
        .env("BRAINIAC_WF_POINT", point)
        .env("BRAINIAC_WF_READY", root.join("ready"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}
#[test]
fn crash_intent_prepared_and_committed_effect_have_distinct_recovery() {
    for point in ["intent", "prepared", "running", "effect"] {
        let (f, j, id) = support::setup("rust");
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        drop(s);
        let mut child = spawn(f.tmp.path(), point);
        let deadline = Instant::now() + Duration::from_secs(15);
        while !f.tmp.path().join("ready").exists() {
            assert!(Instant::now() < deadline);
            assert!(child.try_wait().unwrap().is_none());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(Supervisor::open(&f.work, "test", &j, &f.store).is_err());
        child.kill().unwrap();
        child.wait().unwrap();
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        let report = s.report().unwrap();
        let expected = match point {
            "intent" => "interrupted_before_dispatch",
            "prepared" => "cancelled",
            _ => "",
        };
        if point == "running" {
            assert!(matches!(
                s.guard().unwrap(),
                Guard::ReconciliationRequired { .. }
            ));
            assert!(s.next().is_err());
            continue;
        }
        if point == "effect" {
            assert_eq!(report["guard"]["task"], "task:implement");
            assert_eq!(
                report["state"]["progress"]["task:design"]["outputs"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        } else {
            assert_eq!(report["guard"]["failure"], expected);
            assert!(s.next().is_err());
        }
        assert_eq!(report["state"]["pending"], Value::Null);
    }
}
#[test]
fn surviving_process_group_blocks_takeover_until_observed_absent() {
    let (f, j, id) = support::setup("rust");
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    s.activate(&id).unwrap();
    let p = support::design(&s, "design");
    support::run(&mut s, &p, false).unwrap();
    let p = support::edit(&s, "rust");
    support::run(&mut s, &p, false).unwrap();
    drop(s);
    let mut child = spawn(f.tmp.path(), "process");
    let deadline = Instant::now() + Duration::from_secs(15);
    let db = rusqlite::Connection::open_with_flags(
        j.join("state.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let group = loop {
        let identity: Option<String> = db
            .query_row(
                "SELECT external_identity FROM attempts WHERE action='action:surviving'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(None);
        if let Some(identity) = identity {
            break identity
                .strip_prefix("process-group:")
                .unwrap()
                .parse::<i32>()
                .unwrap();
        }
        assert!(Instant::now() < deadline);
        assert!(child.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(group > 1);
    child.kill().unwrap();
    child.wait().unwrap();
    let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
    assert!(matches!(
        s.guard().unwrap(),
        Guard::ReconciliationRequired { .. }
    ));
    assert!(s.next().is_err());
    let seq = s.report().unwrap()["sequence"].as_u64().unwrap();
    let cancelled = s
        .cancel(seq, "Stop requested while the old process remains alive")
        .unwrap();
    assert_eq!(cancelled["guard"]["kind"], "reconciliation_required");
    drop(s);
    // SAFETY: this group was created by this test's child, is still alive, and
    // is never used as a production recovery strategy for untrusted/reused PIDs.
    assert_eq!(unsafe { libc::kill(-group, libc::SIGKILL) }, 0);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        if matches!(s.guard().unwrap(), Guard::Stopped { .. }) {
            break;
        }
        assert!(Instant::now() < deadline);
        drop(s);
        std::thread::sleep(Duration::from_millis(25));
    }
    let state: String = db
        .query_row(
            "SELECT state FROM attempts WHERE action='action:surviving'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "cancelled");
}

#[test]
fn cancellation_intent_and_interrupted_reasoning_survive_owner_crash() {
    for point in ["cancel-intent", "reasoning-intent"] {
        let (f, j, id) = support::setup("rust");
        let mut s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        s.activate(&id).unwrap();
        drop(s);
        let mut child = spawn(f.tmp.path(), point);
        let end = Instant::now() + Duration::from_secs(15);
        while !f.tmp.path().join("ready").exists() {
            assert!(Instant::now() < end);
            assert!(child.try_wait().unwrap().is_none());
            std::thread::sleep(Duration::from_millis(10));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let s = Supervisor::open(&f.work, "test", &j, &f.store).unwrap();
        let r = s.report().unwrap();
        assert_eq!(
            r["guard"]["reason"],
            if point == "cancel-intent" {
                "cancelled"
            } else {
                "reasoning_interrupted"
            }
        );
        assert!(s.next().is_err());
        if point == "cancel-intent" {
            assert_eq!(r["state"]["progress"]["task:design"]["status"], "satisfied");
            assert_eq!(
                r["state"]["progress"]["task:design"]["outputs"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
        assert_eq!(r["state"]["pending"], Value::Null);
        assert_eq!(r["state"]["reasoningPending"], false);
    }
}
