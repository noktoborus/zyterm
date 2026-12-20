//! Static source descriptions. Reading a manifest never loads native code.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::{
    collections::HashSet,
    io::{self, ErrorKind},
    path::Path,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Label {
    en: String,
    ru: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    id: String,
    name: Label,
    capabilities: Vec<String>,
    #[serde(default)]
    general: Vec<Field>,
    #[serde(default)]
    profile: Vec<Field>,
}

/// One validated control description from a source manifest.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Stable key within this group.
    pub key: String,
    label: Label,
    /// Value type in the manifest.
    #[serde(rename = "type")]
    pub kind: String,
    /// Value used until the user supplies an override.
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    /// Mask a temporary profile string and exclude it from saved answers.
    #[serde(default)]
    pub sensitive: bool,
    choices_from: Option<String>,
    min: Option<i64>,
    max: Option<i64>,
}

/// Answers saved by the user for one source and target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Source type within the plugin.
    pub kind: String,
    /// Discovery ID, absent for fixed sources.
    pub target: Option<String>,
    /// User-facing name, independent of the stored profile ID.
    pub name: String,
    /// Last explicitly saved answers.
    pub values: Map<String, Value>,
}

/// Saved plugin settings. Retain fields for unavailable types and libraries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginSettings {
    /// Values shared across source types in this library.
    pub general: Map<String, Value>,
    /// Overrides keyed by source type ID.
    pub types: BTreeMap<String, Map<String, Value>>,
    /// Named profiles by stable host ID.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, Profile>,
}

/// Validated description of a library and the source types it provides.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(skip)]
    path: std::path::PathBuf,
    id: String,
    abi: u32,
    library: String,
    types: Vec<Source>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.into())
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl Label {
    fn valid(&self) -> bool {
        !self.en.trim().is_empty() && !self.ru.trim().is_empty()
    }
}

impl Field {
    /// Localized control name.
    pub fn label(&self, locale: &str) -> &str {
        if locale == "ru" {
            &self.label.ru
        } else {
            &self.label.en
        }
    }

    /// Inclusive limits for an integer control.
    pub fn range(&self) -> std::ops::RangeInclusive<i64> {
        self.min.unwrap_or(i64::MIN)..=self.max.unwrap_or(i64::MAX)
    }

    /// The type override takes precedence over the shared value and default.
    pub fn value<'a>(&'a self, saved: Option<&'a PluginSettings>, kind: &str) -> Option<&'a Value> {
        saved
            .and_then(|p| {
                p.types
                    .get(kind)
                    .and_then(|m| m.get(&self.key))
                    .or_else(|| p.general.get(&self.key))
            })
            .or(self.default.as_ref())
    }

    fn valid(&self) -> bool {
        if !identifier(&self.key) || !self.label.valid() {
            return false;
        }
        if self.sensitive && (self.kind != "string" || self.default.is_some()) {
            return false;
        }
        let integer = self.kind == "integer";
        if (!integer && (self.min.is_some() || self.max.is_some()))
            || self.min.zip(self.max).is_some_and(|(lo, hi)| lo > hi)
        {
            return false;
        }
        if self.kind == "choice" {
            return self.choices_from.as_deref() == Some("prepare") && self.default.is_none();
        }
        if self.choices_from.is_some() {
            return false;
        }
        self.default.as_ref().is_none_or(|v| self.accepts(v))
    }

    /// Check a saved or edited value against the declared type and limits.
    pub fn accepts(&self, v: &Value) -> bool {
        match self.kind.as_str() {
            "bool" => v.is_boolean(),
            "string" => v.is_string(),
            "integer" => v.as_i64().is_some_and(|n| self.range().contains(&n)),
            "strings" | "target_set" => v
                .as_array()
                .is_some_and(|a| a.iter().all(|s| s.is_string())),
            "map" => v
                .as_object()
                .is_some_and(|m| m.values().all(|s| s.is_string())),
            _ => false,
        }
    }
}

impl Manifest {
    /// Read and validate a manifest without resolving the library.
    pub fn read(path: &Path) -> io::Result<Self> {
        let path = path.canonicalize()?;
        let mut m = Self::parse(&std::fs::read(&path)?)?;
        m.path = path;
        Ok(m)
    }

    fn parse(bytes: &[u8]) -> io::Result<Self> {
        let m: Self = serde_json::from_slice(bytes).map_err(|e| invalid(e.to_string()))?;
        if m.abi != 1 || !identifier(&m.id) || !identifier(&m.library) || m.types.is_empty() {
            return Err(invalid(
                "invalid plugin ID, library stem, ABI or source list",
            ));
        }
        let mut ids = HashSet::new();
        for t in &m.types {
            if !identifier(&t.id)
                || !ids.insert(&t.id)
                || !t.name.valid()
                || t.general.iter().any(|f| f.sensitive)
                || !t.capabilities.iter().all(|c| identifier(c))
            {
                return Err(invalid(format!("invalid or duplicate source {}", t.id)));
            }
            for fields in [&t.general, &t.profile] {
                let mut keys = HashSet::new();
                for f in fields {
                    if !keys.insert(&f.key) || !f.valid() {
                        return Err(invalid(format!(
                            "invalid or duplicate field {}.{}",
                            t.id, f.key
                        )));
                    }
                }
            }
        }
        Ok(m)
    }

    /// Localized source name and whether the window must request targets.
    pub fn source(&self, kind: &str, locale: &str) -> io::Result<(&str, bool)> {
        let t = self
            .types
            .iter()
            .find(|t| t.id == kind)
            .ok_or_else(|| invalid("unknown source type"))?;
        if t.capabilities
            .iter()
            .any(|c| c != "discover" && c != "prepare")
            || t.general.iter().any(|f| f.kind == "choice")
            || (!self.prepares(kind) && t.profile.iter().any(|f| f.kind == "choice"))
        {
            return Err(invalid("source requires unsupported setup"));
        }
        Ok((
            if locale == "ru" {
                &t.name.ru
            } else {
                &t.name.en
            },
            t.capabilities.iter().any(|c| c == "discover"),
        ))
    }

    /// Whether a source needs a live preparation before open.
    pub fn prepares(&self, kind: &str) -> bool {
        self.types
            .iter()
            .any(|t| t.id == kind && t.capabilities.iter().any(|c| c == "prepare"))
    }

    /// Return the settings owner and controls without loading a library.
    pub fn fields(&self, kind: &str) -> Option<(&str, &[Field])> {
        self.types
            .iter()
            .find(|t| t.id == kind)
            .map(|t| (self.id.as_str(), t.general.as_slice()))
    }

    /// Return the profile fields without loading a library.
    pub fn profile(&self, kind: &str) -> Option<(&str, &[Field])> {
        self.types
            .iter()
            .find(|t| t.id == kind)
            .map(|t| (self.id.as_str(), t.profile.as_slice()))
    }

    /// Resolve declared settings before loading code. Ignore keys owned by other types.
    pub fn general(
        &self,
        kind: &str,
        saved: &BTreeMap<String, PluginSettings>,
    ) -> io::Result<Option<Value>> {
        let (id, fields) = self
            .fields(kind)
            .ok_or_else(|| invalid("unknown source type"))?;
        let mut values = Map::new();
        for f in fields {
            let Some(v) = f.value(saved.get(id), kind) else {
                continue;
            };
            if !f.accepts(v) {
                return Err(invalid(format!(
                    "invalid setting {}.{kind}.{}",
                    self.id, f.key
                )));
            }
            values.insert(f.key.clone(), v.clone());
        }
        Ok((!values.is_empty()).then(|| serde_json::json!({"general": values})))
    }

    /// Print source types and available fields without exposing saved values.
    pub fn inspect(&self) {
        println!("{} ABI {} ({})", self.id, self.abi, self.library);
        for t in &self.types {
            println!("{} {} [{}]", t.id, t.name.en, t.capabilities.join(", "));
            for (scope, fields) in [("general", &t.general), ("profile", &t.profile)] {
                for f in fields {
                    println!("  {scope}.{} ({})", f.key, f.kind);
                }
            }
        }
    }

    pub(crate) fn resolve(&self, kind: &str) -> io::Result<std::path::PathBuf> {
        if !self.types.iter().any(|t| t.id == kind) {
            return Err(invalid("unknown source type"));
        }
        let dir = self
            .path
            .parent()
            .ok_or_else(|| invalid("missing directory"))?;
        let lib = dir
            .join(libloading::library_filename(&self.library))
            .canonicalize()?;
        if lib.parent() != Some(dir) {
            return Err(invalid("library outside plugin directory"));
        }
        Ok(lib)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inspect_without_library() {
        let mut m: serde_json::Value =
            serde_json::from_str(include_str!("../plugins/echo/plugin.json")).unwrap();
        let valid = |v: &serde_json::Value| Manifest::parse(v.to_string().as_bytes()).is_ok();
        assert!(valid(&m));
        for change in [
            json!({"abi":2}),
            json!({"library":"../echo"}),
            json!({"types":[m["types"][0],m["types"][0]]}),
        ] {
            let mut bad = m.clone();
            bad.as_object_mut()
                .unwrap()
                .extend(change.as_object().unwrap().clone());
            assert!(!valid(&bad));
        }
        let secret =
            json!({"key":"pin","type":"string","sensitive":true,"label":{"en":"PIN","ru":"ПИН"}});
        m["types"][0]["general"] = json!([secret]);
        assert!(!valid(&m));
        m["types"][0]["general"] = json!([]);
        m["types"][0]["profile"] = json!([secret]);
        assert!(valid(&m));
        m["types"][0]["profile"][0]["default"] = json!("value");
        assert!(!valid(&m));
        let f =
            json!({"key":"speed","type":"integer","min":1,"label":{"en":"Speed","ru":"Скорость"}});
        m["types"][0]["profile"] = json!([f]);
        assert!(valid(&m));
        m["types"][0]["profile"][0]["default"] = json!(0);
        assert!(!valid(&m));
        m["types"][0]["profile"] = json!([f, f]);
        assert!(!valid(&m));
    }
}
