use brainiac_core::protocol::{
    ErrorCode, MAX_BYTES, Message, decode, decode_proposal, encode, read_message,
};
use std::io::{Cursor, Write};
use std::process::{Command, Stdio};

const REQUEST: &[u8] = include_bytes!("../examples/protocol/inspect.json");
const RECORDS: &str = include_str!("fixtures/protocol/records.jsonl");
#[test]
fn all_records_round_trip_and_results_cannot_be_proposals() {
    assert!(decode_proposal(REQUEST).is_ok());
    for line in RECORDS.lines() {
        let m = decode(line.as_bytes()).unwrap();
        assert_eq!(decode(&encode(&m).unwrap()).unwrap(), m);
        assert_eq!(
            decode_proposal(line.as_bytes()),
            Err(ErrorCode::ExpectedProposal)
        );
    }
    let receipt = RECORDS.lines().last().unwrap();
    assert!(decode(receipt.replace("approval:1", "run:1").as_bytes()).is_err());
}

#[test]
fn strict_frames_reject_bad_types_fields_and_versions() {
    for (i, case) in include_str!("fixtures/protocol/invalid.jsonl")
        .lines()
        .enumerate()
    {
        let expected = if i == 0 {
            ErrorCode::UnsupportedVersion
        } else {
            ErrorCode::InvalidMessage
        };
        assert_eq!(decode(case.as_bytes()), Err(expected));
    }
    for input in [
        "{",
        "{}",
        r#"{"schema":"brainiac-protocol/v1","schema":"brainiac-protocol/v2","body":{"error":"too_large"}}"#,
        r#"{"schema":"brainiac-protocol/v1","body":{"error":"too_large"},"issuer":"host"}"#,
    ] {
        assert_eq!(decode(input.as_bytes()), Err(ErrorCode::InvalidMessage));
    }
    let valid = String::from_utf8(REQUEST.to_vec()).unwrap();
    assert!(decode(valid.replace("src/lib.rs", r#"a[[[\"]]]"#).as_bytes()).is_ok());
    assert_eq!(
        decode(format!("{}{}", "[".repeat(40), "]".repeat(40)).as_bytes()),
        Err(ErrorCode::TooDeep)
    );
}
#[test]
fn input_and_output_byte_budgets() {
    let mut exact = REQUEST.to_vec();
    exact.resize(MAX_BYTES, b' ');
    assert!(read_message(exact.as_slice()).is_ok());
    let mut stream = Cursor::new(vec![b' '; MAX_BYTES * 2]);
    assert_eq!(read_message(&mut stream), Err(ErrorCode::TooLarge));
    assert_eq!(stream.position(), (MAX_BYTES + 1) as u64);
    let mut proposal = decode_proposal(REQUEST).unwrap();
    proposal.operation = brainiac_core::protocol::records::Operation::Inspect {
        paths: vec!["x".repeat(MAX_BYTES)],
    };
    assert_eq!(
        encode(&Message::Request(proposal)),
        Err(ErrorCode::TooLarge)
    );
}
#[test]
fn cli_reports_structured_results_and_failures() {
    for (input, ok) in [
        (REQUEST, true),
        (
            include_bytes!("fixtures/protocol/truncated.input").as_slice(),
            false,
        ),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_brainiac"))
            .args(["protocol", "check"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        if ok {
            assert!(output.status.success() && output.stderr.is_empty());
            assert_eq!(decode(&output.stdout), decode(input));
        } else {
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert_eq!(
                decode(&output.stderr),
                Ok(Message::Error(ErrorCode::InvalidMessage))
            );
        }
    }
}
