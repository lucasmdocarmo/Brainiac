//! Read run policy and packages exclusively from its verified capture archive.
use crate::{
    artifact_store::{Result, Store},
    blueprint::{ProjectBlueprint, semantic},
    snapshot,
    workspace::Lease,
};
use std::{
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) fn capture(
    root: &File,
    bp: &ProjectBlueprint,
    files: &mut BTreeMap<PathBuf, Vec<u8>>,
) -> std::result::Result<(), semantic::Diagnostic> {
    let Some(g) = &bp.governance else {
        return Ok(());
    };
    for (name, skills) in [(g.checks.as_ref(), false), (g.skills.as_ref(), true)] {
        let Some(name) = name else {
            continue;
        };
        if !crate::policy::local_name(name) {
            return Err(semantic::Diagnostic::at("unsafe_governance_path", name));
        }
        let bytes = semantic::read_config(root, Path::new(name))?;
        if skills {
            let config = crate::skills::selection::Config::read(&bytes)
                .map_err(|e| semantic::Diagnostic::at(e, name))?;
            for (path, data) in crate::skills::selection::capture(root, &config)? {
                if let Some(old) = files.insert(path.clone().into(), data.clone())
                    && old != data
                {
                    return Err(semantic::Diagnostic::at("configuration_collision", path));
                }
            }
        } else {
            crate::verification::Profile::read(&bytes)
                .map_err(|e| semantic::Diagnostic::at(e, name))?;
        }
        if files.insert(name.into(), bytes).is_some() {
            return Err(semantic::Diagnostic::at("configuration_collision", name));
        }
    }
    Ok(())
}
pub(crate) struct Frozen {
    pub archive: snapshot::FrozenSnapshot,
    pub blueprint: ProjectBlueprint,
}
impl Frozen {
    pub fn load(store: &Store, lease: &Lease) -> Result<Self> {
        let archive = snapshot::load_archive(store, &lease.record.snapshot)?;
        if archive.configuration.as_str() != lease.record.configuration
            || archive.project != lease.record.project
        {
            return Err("frozen_configuration_mismatch");
        }
        let bytes = archive
            .configuration_files
            .get(&archive.blueprint)
            .ok_or("missing_frozen_blueprint")?;
        let blueprint =
            ProjectBlueprint::read(bytes.as_slice()).map_err(|_| "invalid_frozen_blueprint")?;
        Ok(Self { archive, blueprint })
    }
    pub fn config(&self, skills: bool) -> Result<&[u8]> {
        let g = self
            .blueprint
            .governance
            .as_ref()
            .ok_or("governance_not_configured")?;
        let name = if skills { &g.skills } else { &g.checks };
        self.archive
            .configuration_files
            .get(Path::new(name.as_ref().ok_or("governance_not_configured")?))
            .map(Vec::as_slice)
            .ok_or("missing_frozen_configuration")
    }
}
pub(crate) fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > 65536 || crate::protocol::check_depth(bytes).is_err() {
        return Err("governance_input_limit");
    }
    serde_json::from_slice(bytes).map_err(|_| "invalid_governance_document")
}
pub(crate) fn save<T: serde::Serialize>(store: &Store, value: &T) -> Result<String> {
    let mut v = serde_json::to_value(value).map_err(|_| "invalid_governance_record")?;
    v.sort_all_objects();
    store.put(
        &serde_json::to_vec(&v).map_err(|_| "invalid_governance_record")?,
        crate::evidence::MAX_PAYLOAD,
    )
}

pub(crate) fn unique_map<'de, D, V>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, V>, D::Error>
where
    D: serde::Deserializer<'de>,
    V: serde::Deserialize<'de>,
{
    struct Visitor<V>(std::marker::PhantomData<V>);
    impl<'de, V: serde::Deserialize<'de>> serde::de::Visitor<'de> for Visitor<V> {
        type Value = BTreeMap<String, V>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "a map with unique keys")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut values = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, V>()? {
                if values.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate key"));
                }
            }
            Ok(values)
        }
    }
    deserializer.deserialize_map(Visitor(std::marker::PhantomData))
}
