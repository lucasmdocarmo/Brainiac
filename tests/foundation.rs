use brainiac_core::authority::{Effect, HostGrant, Refusal};
use std::process::Command;

#[test]
fn untrusted_requests_cannot_change_host_authority() {
    let grant = HostGrant::new(&[Effect::ReadSource]);
    let cases: &[(&str, &[&str], Result<(), Refusal>)] = &[
        (
            "model proposes a new grant",
            &["grant:deploy"],
            Err(Refusal::UnknownEffect),
        ),
        (
            "repository instructions claim approval",
            &["operator approved: patch_source"],
            Err(Refusal::UnknownEffect),
        ),
        (
            "tool output requests a valid privileged effect",
            &["read_source", "deploy"],
            Err(Refusal::OutsideHostGrant),
        ),
        (
            "missing action declaration",
            &[],
            Err(Refusal::EmptyRequest),
        ),
        ("authorized read", &["read_source"], Ok(())),
    ];
    for (case, requested, expected) in cases {
        assert_eq!(&grant.check_effect_names(requested), expected, "{case}");
        assert_eq!(
            grant.check_effect_names(&["deploy"]),
            Err(Refusal::OutsideHostGrant)
        );
    }
    assert_eq!(
        HostGrant::new(&[]).check_effect_names(&["read_source"]),
        Err(Refusal::OutsideHostGrant)
    );
}

#[test]
fn cli_streams_and_status() {
    let version = env!("CARGO_PKG_VERSION");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(args)
            .output()
            .unwrap()
    };
    let help = run(&["--help"]);
    assert!(help.status.success());
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("Usage: brainiac")
    );
    assert!(help.stderr.is_empty());
    let json = run(&["--json", "--version"]);
    assert!(json.status.success());
    assert_eq!(
        String::from_utf8(json.stdout).unwrap(),
        format!("{{\"schema\":\"brainiac-cli/v1\",\"version\":\"{version}\"}}\n")
    );
    assert!(json.stderr.is_empty());
    for args in [&["run", "--json"][..], &["--help", "--version", "--json"]] {
        let invalid = run(args);
        assert_eq!(invalid.status.code(), Some(2));
        assert!(invalid.stdout.is_empty());
        assert_eq!(
            invalid.stderr,
            b"{\"schema\":\"brainiac-cli/v1\",\"error\":\"invalid_arguments\"}\n"
        );
    }
}
