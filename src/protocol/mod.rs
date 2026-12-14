//! Versioned, bounded envelopes for the Brainiac core.
/// IDs carry their domain at compile time and validate their prefix on the wire.
/// ```compile_fail
/// use brainiac_core::protocol::records::{ApprovalId, RunId};
/// let run = RunId::try_from(String::from("run:1")).unwrap();
/// let approval: ApprovalId = run;
/// ```
pub mod records;
use records::{ActionProposal, Record};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::io::{self, Read, Write};

pub const VERSION: &str = "brainiac-protocol/v1";
pub const MAX_BYTES: usize = 64 * 1024;
pub const MAX_DEPTH: usize = 32;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    Request(ActionProposal),
    Result(Record),
    Error(ErrorCode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    TooLarge,
    TooDeep,
    InvalidMessage,
    UnsupportedVersion,
    ExpectedProposal,
    InputError,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame<'a> {
    schema: std::borrow::Cow<'a, str>,
    #[serde(borrow)]
    body: &'a RawValue,
}

/// Check the structural nesting budget before handing even an unknown field to serde.
pub(crate) fn check_depth(bytes: &[u8]) -> Result<(), ErrorCode> {
    let (mut quoted, mut escaped, mut depth) = (false, false, 0usize);
    for &b in bytes {
        if quoted {
            if escaped {
                escaped = false
            } else if b == b'\\' {
                escaped = true
            } else if b == b'"' {
                quoted = false
            }
        } else {
            match b {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > MAX_DEPTH {
                        return Err(ErrorCode::TooDeep);
                    }
                }
                b'}' | b']' => depth = depth.checked_sub(1).ok_or(ErrorCode::InvalidMessage)?,
                _ => (),
            }
        }
    }
    Ok(())
}

pub fn decode(bytes: &[u8]) -> Result<Message, ErrorCode> {
    if bytes.len() > MAX_BYTES {
        return Err(ErrorCode::TooLarge);
    }
    check_depth(bytes)?;
    let frame: Frame = serde_json::from_slice(bytes).map_err(|_| ErrorCode::InvalidMessage)?;
    if frame.schema != VERSION {
        return Err(ErrorCode::UnsupportedVersion);
    }
    serde_json::from_str(frame.body.get()).map_err(|_| ErrorCode::InvalidMessage)
}

/// Provider ingress accepts only an action proposal. Receipts and results belong
/// to other channels and never yield a grant here.
pub fn decode_proposal(bytes: &[u8]) -> Result<ActionProposal, ErrorCode> {
    match decode(bytes)? {
        Message::Request(p) => Ok(p),
        _ => Err(ErrorCode::ExpectedProposal),
    }
}

pub fn read_message(reader: impl Read) -> Result<Message, ErrorCode> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| ErrorCode::InputError)?;
    decode(&bytes)
}

#[derive(Default)]
struct BoundedBuffer(Vec<u8>);
impl Write for BoundedBuffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > MAX_BYTES - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub fn encode(message: &Message) -> Result<Vec<u8>, ErrorCode> {
    #[derive(Serialize)]
    struct Output<'a> {
        schema: &'static str,
        body: &'a Message,
    }
    let mut out = BoundedBuffer::default();
    serde_json::to_writer(
        &mut out,
        &Output {
            schema: VERSION,
            body: message,
        },
    )
    .map_err(|_| ErrorCode::TooLarge)?;
    Ok(out.0)
}
