//! Native Brainiac foundation. The CLI and library share the same handlers.
pub mod authority;
pub mod blueprint;
pub mod discovery;
pub mod help;
#[cfg(unix)]
pub mod kit;
pub mod protocol;
pub mod reasoning;
pub mod task_plan;

use std::ffi::OsString;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Produces one successful output line (possibly multiline help) or a diagnostic.
/// Arguments exclude the executable name. The caller owns I/O and exit status.
pub fn handle_cli(args: impl IntoIterator<Item = OsString>) -> Result<String, &'static str> {
    let mut command = None;
    let mut json = false;
    let mut invalid = false;
    for arg in args {
        match arg.to_str() {
            Some("--json") if !json => json = true,
            Some("--help") if command.is_none() => command = Some("help"),
            Some("--version") if command.is_none() => command = Some("version"),
            _ => invalid = true,
        }
    }
    if invalid {
        return Err(if json {
            r#"{"schema":"brainiac-cli/v1","error":"invalid_arguments"}"#
        } else {
            "Invalid arguments. Run brainiac --help."
        });
    }
    match (command, json) {
        (Some("version"), true) => Ok(format!(
            r#"{{"schema":"brainiac-cli/v1","version":"{VERSION}"}}"#
        )),
        (Some("version"), false) => Ok(format!("brainiac {VERSION}")),
        (_, true) => Ok(r#"{"schema":"brainiac-cli/v1","commands":["--help","--version","help","init","skills","skill show","doctor","protocol check","provider schema","provider route-schema","provider normalize","provider budget-schema","provider egress-schema","provider egress-check","provider http-schema","provider live-schema","provider wire-replay","provider live","provider smoke","provider budget-status","provider replay","context schema","context select","blueprint schema","blueprint validate","inspect","blueprint check","snapshot capture","snapshot verify","policy check","workspace create","workspace cleanup","evidence record","evidence verify","journal recover","skill schema","skill check","candidate inspect","patch schema","patch preview","patch apply","patch reconcile","command schema","command run","script schema","script request-schema","script check","script request-digest","script replay","toolchain inspect","toolchain schema","check schema","check options-schema","check inspect","check plan","check run","verify schema","verify request-schema","verify evaluate","skill selection-schema","skill request-schema","skill select","skill verify-lock","spec input-schema","spec draft-schema","spec schema","spec prepare","spec plan","plan input-schema","plan draft-schema","plan schema","plan prepare","plan generate","workflow start","workflow status","workflow complete","workflow export","workflow next","workflow step","workflow retry","workflow diagnose","workflow repair","workflow cancel","workflow review-prepare","workflow review","workflow review-dispose","workflow review-schema","workflow disposition-digest"],"options":["--json"]}"#.into()),
        (_, false) => Ok(help::overview(help::Paint(false))),
    }
}

#[cfg(unix)]
mod bounded_fs;
#[cfg(unix)]
pub mod snapshot;

#[cfg(unix)]
pub mod artifact_store;
#[cfg(unix)]
pub mod evidence;
pub mod policy;
#[cfg(unix)]
pub mod workspace;

#[cfg(unix)]
pub mod local_commands;

#[cfg(unix)]
pub mod journal;
#[cfg(unix)]
pub mod skills;

#[cfg(unix)]
pub mod candidate;
#[cfg(unix)]
pub mod executor;
#[cfg(unix)]
pub mod patch;

#[cfg(test)]
extern crate self as brainiac_core;

#[cfg(unix)]
pub mod checks;
#[cfg(unix)]
pub mod toolchain;

#[cfg(unix)]
pub mod governance;
#[cfg(unix)]
pub mod verification;

pub mod feature_spec;

#[cfg(unix)]
pub mod supervisor;

pub mod control;
pub mod review;

#[cfg(unix)]
mod ownership;

#[cfg(unix)]
pub mod provider;

#[cfg(unix)]
pub mod context;
