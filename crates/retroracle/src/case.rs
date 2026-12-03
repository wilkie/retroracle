//! Cases: the questions, found by convention (`SPEC.md`, 6).
//!
//! A file in the cases directory is a case, named by its path there less its
//! extension: `cases/arithmetic/sums.c` is `arithmetic/sums`. A file of the
//! same name ending `.toml` beside it, its sidecar, says anything else. A
//! simple case needs none.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::config::Project;
use crate::hash::CaseHash;

/// What a case says of itself, beside its source.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sidecar {
    /// For people: what the case asks.
    pub about: Option<String>,
    /// The configurations it is recorded on, where not only the default.
    pub configurations: Option<Vec<String>>,
    /// The seconds a run of it is given.
    pub timeout: Option<f64>,
    /// The media a replay of it needs (`SPEC.md`, 10.4).
    #[serde(default)]
    pub needs: Vec<String>,
    /// Its scripted input.
    #[serde(default)]
    pub timeline: Vec<toml::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub id: String,
    pub source: PathBuf,
    /// What the reference is given: what is built from the source, or the
    /// source itself.
    pub stimulus: PathBuf,
    pub sidecar: Sidecar,
}

/// Every file under a directory with an extension, in order. A directory
/// that is not there has none.
pub(crate) fn walk(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|found| found == extension) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// A file's path in a directory, less its extension, with `/` between: an
/// id.
pub(crate) fn id_of(directory: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(directory).ok()?.with_extension("");
    let parts: Option<Vec<&str>> = inside.iter().map(|part| part.to_str()).collect();
    Some(parts?.join("/"))
}

/// The cases of a project whose `oracle.toml` is in `directory`.
pub fn discover(directory: &Path, project: &Project) -> Result<Vec<Case>, String> {
    let cases = directory.join(&project.cases.directory);
    let built = directory.join(&project.paths.build).join("cases");
    let mut found = Vec::new();

    for source in walk(&cases, &project.cases.source) {
        let id = id_of(&cases, &source)
            .ok_or_else(|| format!("{}: not a name a case can have", source.display()))?;
        let sidecar_path = source.with_extension("toml");
        let sidecar = match fs::read_to_string(&sidecar_path) {
            Ok(text) => {
                toml::from_str(&text).map_err(|e| format!("{}: {e}", sidecar_path.display()))?
            }
            Err(_) => Sidecar::default(),
        };
        let stimulus = match &project.cases.stimulus {
            Some(extension) => built.join(format!("{id}.{extension}")),
            None => source.clone(),
        };
        found.push(Case {
            id,
            source,
            stimulus,
            sidecar,
        });
    }
    Ok(found)
}

impl Case {
    /// The timeline as a recording holds it.
    pub fn timeline(&self) -> Vec<Value> {
        self.sidecar
            .timeline
            .iter()
            .map(|step| serde_json::to_value(step).expect("a timeline's step is JSON"))
            .collect()
    }

    /// The case's hash: over the stimulus as it is built now, and the
    /// timeline. What a sidecar says for people is no part of it.
    pub fn hash(&self) -> Result<String, String> {
        let stimulus =
            fs::read(&self.stimulus).map_err(|e| format!("{}: {e}", self.stimulus.display()))?;
        let mut hash = CaseHash::new().part("stimulus", &stimulus);
        if !self.sidecar.timeline.is_empty() {
            let timeline = serde_json::to_vec(&self.timeline()).expect("a timeline is JSON");
            hash = hash.part("timeline", &timeline);
        }
        Ok(hash.finish())
    }

    /// The configurations it is recorded on: those it names, or the
    /// project's default.
    pub fn configurations(&self, project: &Project) -> Result<Vec<String>, String> {
        match &self.sidecar.configurations {
            Some(named) => {
                for name in named {
                    project
                        .resolve(name)
                        .map_err(|e| format!("case {}: {e}", self.id))?;
                }
                Ok(named.clone())
            }
            None => project
                .default_configuration()
                .map(|name| vec![name.to_string()])
                .ok_or_else(|| {
                    format!(
                        "case {}: names no configuration, and none is the default",
                        self.id
                    )
                }),
        }
    }
}

/// The cases a person named: each by its id, or a suite by its prefix ending
/// in `/`. None named is all of them.
pub fn select<'a>(cases: &'a [Case], named: &[&str]) -> Result<Vec<&'a Case>, String> {
    if named.is_empty() {
        return Ok(cases.iter().collect());
    }
    let mut selected = Vec::new();
    for name in named {
        let before = selected.len();
        selected.extend(
            cases.iter().filter(|case| {
                case.id == *name || (name.ends_with('/') && case.id.starts_with(name))
            }),
        );
        if selected.len() == before {
            return Err(format!("{name}: no such case"));
        }
    }
    Ok(selected)
}
