//! Host-only credential and egress boundary for trusted native connectors.
//! No HTTP implementation, environment lookup, raw diagnostic or project executor.
use super::{ErrorClass, Event, Route, Stream, Transport};
use crate::{artifact_store::Result, bounded_fs, control::Control, reasoning};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs::File, os::unix::fs::MetadataExt, path::Path};

pub const VERSION: &str = "brainiac-provider-egress/v1";
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Offline,
    NoEgress,
    Live,
}
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Destination {
    pub provider: String,
    /// Exact canonical HTTPS URL; no userinfo, port override, query or redirect.
    pub endpoint: String,
    /// Single private-file name, never credential bytes or an environment name.
    pub credential: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Config {
    pub api_version: String,
    pub mode: Mode,
    /// Entire reasoning request is the allowed data class; byte limit is explicit.
    pub max_request_bytes: usize,
    pub destinations: Vec<Destination>,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
}
fn endpoint(s: &str) -> bool {
    if s.len() > 512 {
        return false;
    }
    let Some((host, path)) = s.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    // Intentionally restricted grammar rather than a permissive URL parser.
    // DNS names only, default TLS port 443, nonempty literal path segments.
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label.as_bytes()[0].is_ascii_alphanumeric()
                && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && host
            .rsplit('.')
            .next()
            .is_some_and(|s| s.bytes().all(|b| b.is_ascii_lowercase()))
        && path.split('/').all(|s| {
            !s.is_empty()
                && s != "."
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        if self.api_version != VERSION
            || self.max_request_bytes == 0
            || self.max_request_bytes > 65536
            || self.destinations.len() > 16
        {
            return Err("invalid_provider_egress_config");
        }
        let mut providers = BTreeSet::new();
        for d in &self.destinations {
            if !identifier(&d.provider)
                || !identifier(&d.credential)
                || !endpoint(&d.endpoint)
                || !providers.insert(&d.provider)
                || crate::snapshot::sensitive_bytes(
                    serde_json::to_string(d)
                        .map_err(|_| "invalid_provider_destination")?
                        .as_bytes(),
                )
            {
                return Err("invalid_provider_destination");
            }
        }
        Ok(())
    }
    /// Diagnostic validation only. JSON configuration does not authenticate a host.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 32768 || crate::protocol::check_depth(bytes).is_err() {
            return Err("provider_egress_config_limit");
        }
        let c: Self =
            serde_json::from_slice(bytes).map_err(|_| "invalid_provider_egress_config")?;
        c.validate()?;
        Ok(c)
    }
}

/// Contains no serializable path or Debug representation. Host must supply every
/// target, workspace, artifact and ledger root to exclude. Same-user host is trusted.
pub struct Vault {
    root: File,
}
impl Vault {
    pub fn open(root: &Path, excluded_roots: &[&Path]) -> Result<Self> {
        if !root.is_absolute() || excluded_roots.is_empty() {
            return Err("invalid_credential_root");
        }
        let canonical = root
            .canonicalize()
            .map_err(|_| "credential_root_unavailable")?;
        // A canonical, no-link absolute path is required (macOS /private/tmp, not /tmp).
        if canonical != root {
            return Err("invalid_credential_root");
        }
        for excluded in excluded_roots {
            let excluded = excluded
                .canonicalize()
                .map_err(|_| "invalid_credential_boundary")?;
            if canonical.starts_with(&excluded) || excluded.starts_with(&canonical) {
                return Err("credential_root_overlap");
            }
        }
        let slash =
            bounded_fs::directory(Path::new("/")).map_err(|_| "credential_root_unavailable")?;
        let root = bounded_fs::open_relative(
            &slash,
            root.strip_prefix("/")
                .map_err(|_| "invalid_credential_root")?,
            true,
        )
        .map_err(|_| "credential_root_unavailable")?;
        private(&root, true)?;
        Ok(Self { root })
    }
    fn resolve(&self, reference: &str) -> Result<Credential> {
        if !identifier(reference) {
            return Err("invalid_credential_reference");
        }
        private(&self.root, true)?;
        let file = bounded_fs::open_relative(&self.root, Path::new(reference), false)
            .map_err(|_| "credential_unavailable")?;
        private(&file, false)?;
        let bytes = bounded_fs::bytes(&file, 4096).map_err(|_| "invalid_credential")?;
        if !(16..=4096).contains(&bytes.len()) || !bytes.iter().all(|b| (0x21..=0x7e).contains(b)) {
            return Err("invalid_credential");
        }
        Ok(Credential(bytes))
    }
}
fn private(file: &File, directory: bool) -> Result<()> {
    let m = file.metadata().map_err(|_| "credential_unavailable")?;
    if m.uid() != rustix::process::geteuid().as_raw()
        || m.mode() & 0o7777 != if directory { 0o700 } else { 0o600 }
        || (directory && !m.is_dir())
        || (!directory && (!m.is_file() || m.nlink() != 1))
    {
        return Err("insecure_credential_permissions");
    }
    Ok(())
}
/// Only trusted connector code receives this borrow. It has no Debug/Serialize,
/// Clone, environment export or public constructor. Memory zeroization is not claimed.
/// ```compile_fail
/// use brainiac_core::provider::security::Credential;
/// fn persist(secret: &Credential) { let _ = serde_json::to_vec(secret); }
/// ```
pub struct Credential(Vec<u8>);
impl Credential {
    /// Use solely to construct the authentication header to the authorized endpoint.
    pub fn header_value(&self) -> &[u8] {
        &self.0
    }
    pub(crate) fn contains(&self, value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(s) => s.as_bytes().windows(self.0.len()).any(|w| w == self.0),
            serde_json::Value::Array(a) => a.iter().any(|v| self.contains(v)),
            serde_json::Value::Object(o) => o.iter().any(|(k, v)| {
                self.contains(&serde_json::Value::String(k.clone())) || self.contains(v)
            }),
            _ => false,
        }
    }
}
/// A borrowed destination constructed only after host-policy checks.
/// Connectors must verify TLS, disable redirects/proxies/env credentials and
/// hidden retries, bound wire buffers and poll Control. No arbitrary plugin code.
pub struct AuthorizedDestination<'a> {
    endpoint: &'a str,
}
impl AuthorizedDestination<'_> {
    pub fn endpoint(&self) -> &str {
        self.endpoint
    }
    pub fn redirect(&self, _: &str) -> Result<()> {
        Err("provider_redirect_denied")
    }
}
pub trait Connector {
    fn stream(
        &mut self,
        destination: &AuthorizedDestination<'_>,
        credential: &Credential,
        request: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> std::result::Result<(), ErrorClass>;
}
/// Construct only from authenticated host settings. Generic connectors are trusted
/// code, not OS-confined plugins. Offline Fixture remains independently usable.
pub struct Guarded<C> {
    config: Config,
    vault: Vault,
    connector: C,
}
impl<C: Connector> Guarded<C> {
    pub fn new(config: Config, vault: Vault, connector: C) -> Result<Self> {
        config.validate()?;
        Ok(Self {
            config,
            vault,
            connector,
        })
    }
    fn prepare(
        &self,
        request: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
    ) -> Result<Credential> {
        control.check()?;
        if self.config.mode != Mode::Live {
            return Err("provider_egress_denied");
        }
        route.validate()?;
        request.digest()?;
        let destination = self
            .config
            .destinations
            .iter()
            .find(|d| d.provider == route.provider)
            .ok_or("provider_destination_denied")?;
        let input = serde_json::to_vec(request).map_err(|_| "invalid_reasoning_request")?;
        if input.len() > self.config.max_request_bytes {
            return Err("provider_request_limit");
        }
        if crate::snapshot::sensitive_bytes(&input) {
            return Err("sensitive_provider_input");
        }
        let credential = self.vault.resolve(&destination.credential)?;
        // Decode strings, including JSON escapes, before matching literal credentials.
        let input_value = serde_json::json!({"request":request,"route":route,"config":self.config});
        if credential.contains(&input_value) {
            return Err("sensitive_provider_input");
        }
        Ok(credential)
    }
}
impl<C: Connector> Transport for Guarded<C> {
    fn preflight(
        &mut self,
        request: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
    ) -> Result<()> {
        self.prepare(request, route, control).map(|_| ())
    }
    fn stream(
        &mut self,
        request: &reasoning::Request,
        route: &Route,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        self.stream_bounded(request, route, 65536, control, emit)
    }
    fn stream_bounded(
        &mut self,
        request: &reasoning::Request,
        route: &Route,
        limit: usize,
        control: &Control<'_>,
        emit: &mut dyn FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        let credential = self.prepare(request, route, control)?;
        let destination = self
            .config
            .destinations
            .iter()
            .find(|d| d.provider == route.provider)
            .ok_or("provider_destination_denied")?;
        control.check()?;
        let authorized = AuthorizedDestination {
            endpoint: &destination.endpoint,
        };
        let mut events = Vec::new();
        let mut stream = Stream::new(request, route, limit)?;
        let result = self.connector.stream(
            &authorized,
            &credential,
            request,
            route,
            control,
            &mut |event| {
                // Stream poisons even if a connector ignores a sink error.
                stream.push(event.clone(), control)?;
                events.push(event);
                Ok(())
            },
        );
        control.check()?;
        // Never expose connector diagnostics, response bodies, headers or URLs.
        result.map_err(|_| "provider_transport_failed")?;
        let response = stream.finish(control)?;
        if credential
            .contains(&serde_json::to_value(&response).map_err(|_| "invalid_provider_response")?)
        {
            return Err("sensitive_provider_output");
        }
        // Failed streams never expose partial proposals, even to direct sinks.
        if response.termination == super::End::Failed {
            events.retain(|e| {
                matches!(
                    e,
                    Event::Start { .. }
                        | Event::Usage { .. }
                        | Event::Error { .. }
                        | Event::End { .. }
                )
            });
        }
        for event in &events {
            if credential
                .contains(&serde_json::to_value(event).map_err(|_| "invalid_provider_event")?)
            {
                return Err("sensitive_provider_output");
            }
        }
        for event in events {
            control.check()?;
            emit(event)?;
        }
        Ok(())
    }
}
