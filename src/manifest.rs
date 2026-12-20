//! Static source descriptions. Reading a manifest never loads native code.

use serde::Deserialize;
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    key: String,
    label: Label,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    default: Option<serde_json::Value>,
    choices_from: Option<String>,
    min: Option<i64>,
    max: Option<i64>,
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
    fn valid(&self) -> bool {
        if !identifier(&self.key) || !self.label.valid() {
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
        let value = self.default.as_ref();
        match self.kind.as_str() {
            "bool" => value.is_none_or(|v| v.is_boolean()),
            "string" => value.is_none_or(|v| v.is_string()),
            "integer" => value.is_none_or(|v| {
                v.as_i64().is_some_and(|n| {
                    self.min.is_none_or(|lo| n >= lo) && self.max.is_none_or(|hi| n <= hi)
                })
            }),
            "strings" | "target_set" => value.is_none_or(|v| {
                v.as_array()
                    .is_some_and(|a| a.iter().all(|s| s.is_string()))
            }),
            "map" => value.is_none_or(|v| {
                v.as_object()
                    .is_some_and(|m| m.values().all(|s| s.is_string()))
            }),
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
        if t.capabilities.iter().any(|c| c != "discover")
            || !t.general.is_empty()
            || !t.profile.is_empty()
        {
            return Err(invalid("source requires unsupported setup"));
        }
        Ok((
            if locale == "ru" {
                &t.name.ru
            } else {
                &t.name.en
            },
            !t.capabilities.is_empty(),
        ))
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
