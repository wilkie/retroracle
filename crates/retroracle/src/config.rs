//! A project's `oracle.toml`: its media, its hosts and its configurations,
//! each written once and read by the recorder and the replay alike
//! (`SPEC.md`, 5).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::media::Media;
use crate::wire::Encoding;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub project: Name,
    #[serde(default)]
    pub paths: Paths,
    #[serde(default)]
    pub cases: Cases,
    #[serde(default)]
    pub media: BTreeMap<String, Media>,
    #[serde(default)]
    pub host: BTreeMap<String, Host>,
    #[serde(default)]
    pub configuration: BTreeMap<String, Declared>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Name {
    pub name: String,
}

/// Where things are, from the directory `oracle.toml` is in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Paths {
    /// Fetched media: never committed.
    pub cache: PathBuf,
    /// What is built from media: never committed.
    pub build: PathBuf,
    /// Media the person supplies: never committed.
    pub supplied: PathBuf,
    pub recordings: PathBuf,
    pub gaps: PathBuf,
}

impl Default for Paths {
    fn default() -> Self {
        Self {
            cache: ".cache".into(),
            build: "build".into(),
            supplied: "supplied".into(),
            recordings: "recordings".into(),
            gaps: "gaps.toml".into(),
        }
    }
}

/// Where a project's cases are, and how each becomes what the reference is
/// given (`SPEC.md`, 6.2).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cases {
    /// The directory of them: a case's id is its path in it, less its
    /// extension.
    pub directory: PathBuf,
    /// The extension of a case's source.
    pub source: String,
    /// The extension of the stimulus built from it, kept in the build
    /// directory. Where there is none, the source is itself the stimulus.
    pub stimulus: Option<String>,
    /// The command that builds one: `{source}`, `{stimulus}`, `{case}` and
    /// `{oracle}` are filled in. It runs in the oracle's directory.
    pub build: Vec<String>,
    /// How a stimulus reaches the reference, where that is not the way a
    /// person's would: `injected`.
    pub placed_by: Option<String>,
}

impl Default for Cases {
    fn default() -> Self {
        Self {
            directory: "cases".into(),
            source: "c".into(),
            stimulus: None,
            build: Vec::new(),
            placed_by: None,
        }
    }
}

/// An emulator or runtime a reference runs on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    /// Which of retroracle's drivers runs it: `command`, a program of the
    /// project's that is handed the stimulus and writes the records; `mame`.
    pub driver: String,
    pub command: String,
    /// What the command is given. `{stimulus}`, `{output}`, `{run}`,
    /// `{oracle}`, `{case}`, `{configuration}`, `{option.NAME}` and
    /// `{media.NAME}` are filled in.
    #[serde(default)]
    pub args: Vec<String>,
    /// The arguments that make it say its version.
    pub version_args: Option<Vec<String>>,
    /// The version the recordings were made on. Another is refused, since an
    /// oracle that changes underneath is not an oracle.
    pub version: Option<String>,
    /// The seconds a run is given, where its case does not say.
    pub timeout: Option<f64>,
}

/// A configuration as it is written: perhaps only what it changes of
/// another.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declared {
    pub extends: Option<String>,
    pub label: Option<String>,
    pub media: Option<Vec<String>>,
    pub host: Option<String>,
    pub encoding: Option<Encoding>,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub options: BTreeMap<String, toml::Value>,
}

/// A configuration whole: one complete reference.
#[derive(Debug, Clone, PartialEq)]
pub struct Configuration {
    pub name: String,
    pub label: String,
    pub media: Vec<String>,
    pub host: String,
    pub encoding: Encoding,
    pub options: BTreeMap<String, toml::Value>,
}

impl Project {
    /// Reads an `oracle.toml`, refusing one that does not hold together.
    pub fn parse(text: &str) -> Result<Self, String> {
        let project: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        let defaults: Vec<&String> = project
            .configuration
            .iter()
            .filter(|(_, c)| c.default)
            .map(|(name, _)| name)
            .collect();
        if defaults.len() > 1 {
            return Err(format!("more than one default configuration: {defaults:?}"));
        }
        for name in project.configuration.keys() {
            project.resolve(name)?;
        }
        Ok(project)
    }

    /// Reads the `oracle.toml` of a directory.
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = directory.join("oracle.toml");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The configuration a case is recorded on where it names none.
    pub fn default_configuration(&self) -> Option<&str> {
        self.configuration
            .iter()
            .find(|(_, c)| c.default)
            .map(|(name, _)| name.as_str())
    }

    /// A configuration made whole: what it extends, with what it changes.
    pub fn resolve(&self, name: &str) -> Result<Configuration, String> {
        // From the one named back to the one that extends nothing.
        let mut chain = Vec::new();
        let mut next = Some(name.to_string());
        while let Some(current) = next.take() {
            if chain.iter().any(|(seen, _)| *seen == current) {
                return Err(format!(
                    "configuration {name}: extends itself, by way of {current}"
                ));
            }
            let declared = self
                .configuration
                .get(&current)
                .ok_or_else(|| format!("configuration {current}: not declared"))?;
            next.clone_from(&declared.extends);
            chain.push((current, declared));
        }

        let first = |pick: fn(&Declared) -> bool| {
            chain
                .iter()
                .map(|(_, declared)| *declared)
                .find(|d| pick(d))
        };
        let label = first(|d| d.label.is_some()).and_then(|d| d.label.clone());
        let media = first(|d| d.media.is_some()).and_then(|d| d.media.clone());
        let host = first(|d| d.host.is_some()).and_then(|d| d.host.clone());
        let encoding = first(|d| d.encoding.is_some()).and_then(|d| d.encoding);

        let mut options = BTreeMap::new();
        for (_, declared) in chain.iter().rev() {
            options.extend(declared.options.clone());
        }

        let host = host.ok_or_else(|| format!("configuration {name}: no host"))?;
        if !self.host.contains_key(&host) {
            return Err(format!("configuration {name}: host {host} is not declared"));
        }
        let media = media.unwrap_or_default();
        if let Some(missing) = media.iter().find(|m| !self.media.contains_key(*m)) {
            return Err(format!(
                "configuration {name}: media {missing} is not declared"
            ));
        }
        Ok(Configuration {
            name: name.to_string(),
            label: label.ok_or_else(|| format!("configuration {name}: no label"))?,
            media,
            host,
            encoding: encoding.unwrap_or_default(),
            options,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALMLOOM: &str = include_str!("../../../examples/palmloom/oracle.toml");

    #[test]
    fn palmlooms() {
        let project = Project::parse(PALMLOOM).unwrap();
        assert_eq!(project.project.name, "palmloom");
        assert_eq!(project.cases.directory, Path::new("probes"));
        assert!(matches!(&project.media["rom-iii-30"], Media::Fetch { .. }));
        assert_eq!(
            project.paths.recordings,
            Path::new("recordings"),
            "what is not said is the default"
        );
        assert_eq!(project.default_configuration(), Some("iii-30"));

        let reference = project.resolve("iii-30").unwrap();
        assert_eq!(reference.media, ["rom-iii-30"]);
        assert_eq!(reference.host, "mame");
        assert_eq!(reference.options["driver"].as_str(), Some("palmiii"));
        assert_eq!(reference.options["ramsize"].as_str(), Some("2M"));

        // The debug ROM's is the reference's but for its ROM and its BIOS.
        let debug = project.resolve("iii-30-debug").unwrap();
        assert_eq!(debug.media, ["rom-iii-30-debug"]);
        assert_eq!(debug.options["bios"].as_str(), Some("3.0ed"));
        assert_eq!(debug.options["driver"], reference.options["driver"]);
        assert_eq!(debug.host, "mame");
        assert_ne!(debug.label, reference.label);
    }

    #[test]
    fn what_is_refused() {
        let with = |configurations: &str| {
            Project::parse(&format!(
                "[project]\nname = \"p\"\n[host.mame]\ndriver = \"mame\"\ncommand = \"mame\"\n{configurations}"
            ))
        };
        assert!(
            with("[configuration.a]\nlabel = \"A\"")
                .unwrap_err()
                .contains("no host")
        );
        assert!(
            with("[configuration.a]\nhost = \"mame\"")
                .unwrap_err()
                .contains("no label")
        );
        assert!(
            with("[configuration.a]\nlabel = \"A\"\nhost = \"qemu\"")
                .unwrap_err()
                .contains("qemu is not declared")
        );
        assert!(
            with("[configuration.a]\nlabel = \"A\"\nhost = \"mame\"\nmedia = [\"rom\"]")
                .unwrap_err()
                .contains("media rom")
        );
        assert!(
            with("[configuration.a]\nextends = \"b\"")
                .unwrap_err()
                .contains("b: not declared")
        );
        assert!(
            with("[configuration.a]\nextends = \"b\"\n[configuration.b]\nextends = \"a\"")
                .unwrap_err()
                .contains("extends itself")
        );
        let two = "[configuration.a]\nlabel = \"A\"\nhost = \"mame\"\ndefault = true\n[configuration.b]\nextends = \"a\"\ndefault = true";
        assert!(with(two).unwrap_err().contains("more than one default"));
        assert!(
            with("[configuration.a]\nlabel = \"A\"\nhost = \"mame\"\nmachine = \"x\"")
                .unwrap_err()
                .contains("unknown field")
        );
    }
}
