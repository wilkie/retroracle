//! Recording: one run of a case on a configuration, and what becomes of it
//! (`SPEC.md`, 9).
//!
//! A run starts from a scratch directory of its own, hands the stimulus to
//! the host, waits for the end marker, and validates what was written. Only
//! a complete run makes a recording; every other outcome is told apart, and
//! keeps its scratch directory and the host's log to be looked at.
//!
//! A recording is written only when the reference gives the same answer
//! each time it is asked: "a probe whose records are not the same each time
//! is not yet an oracle."

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::case::{self, Case};
use crate::compare::{Outcome as Compared, compare};
use crate::config::{self, Project};
use crate::host::{Ended, Run};
use crate::media::{self, State};
use crate::recording::{Host, Observation, Recording, Reference, SCHEMA};
use crate::wire::{self, WireError};

/// How a run ended (`SPEC.md`, 9.2).
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The end marker arrived and the output validates.
    Complete(Box<Recording>),
    /// The host ran and the stimulus wrote nothing.
    Silent,
    /// Records arrived, the host ended, and the end marker did not arrive.
    Truncated { records: usize },
    /// No end marker within the budget.
    Timeout,
    /// The host itself failed, with this exit code.
    HostFailed { code: Option<i32> },
    /// Something was written that is not the wire format.
    Invalid(WireError),
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Complete(_) => write!(f, "complete"),
            Self::Silent => write!(f, "silent: the host ran and nothing was written"),
            Self::Truncated { records } => {
                write!(f, "truncated: {records} records and no end marker")
            }
            Self::Timeout => write!(f, "timeout: no end marker within the budget"),
            Self::HostFailed { code: Some(code) } => write!(f, "host-failed: it exited {code}"),
            Self::HostFailed { code: None } => write!(f, "host-failed: a signal ended it"),
            Self::Invalid(error) => write!(f, "invalid: {error}"),
        }
    }
}

/// One run.
#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub outcome: Outcome,
    /// The run's directory: kept, with `host.log` and what was written,
    /// unless the run was complete.
    pub scratch: PathBuf,
    pub log_tail: String,
}

/// What the recording there already was, beside the new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    Nothing,
    Same,
    /// What changed, by observation and record.
    Changed(Vec<String>),
}

/// What became of recording a case.
#[derive(Debug, Clone, PartialEq)]
pub enum Recorded {
    /// The reference answered, and the same each time.
    Stable {
        recording: Box<Recording>,
        runs: usize,
        before: Before,
        written: bool,
    },
    /// The reference answered, and not the same each time. Nothing is
    /// written: this is the reference's, not a subject's failure.
    Unstable { differences: Vec<String> },
    /// A run that was not complete.
    Failed(Attempt),
}

/// Where a case stands with its recording (`SPEC.md`, 8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Recorded,
    /// No recording.
    Missing,
    /// The case is no longer the one recorded.
    Stale,
    /// The stimulus is not built, so it cannot be told.
    Unbuilt,
}

/// A project's oracle, opened to be recorded.
#[derive(Debug, Clone)]
pub struct Recorder {
    pub project: Project,
    /// Where `oracle.toml` is.
    pub directory: PathBuf,
    /// Each host's version, asked once: an emulator can be slow to say.
    versions: Arc<Mutex<BTreeMap<String, String>>>,
}

impl Recorder {
    pub fn open(directory: &Path) -> Result<Self, String> {
        let directory = directory
            .canonicalize()
            .map_err(|e| format!("{}: {e}", directory.display()))?;
        Ok(Self {
            project: Project::load(&directory)?,
            directory,
            versions: Arc::default(),
        })
    }

    pub fn cases(&self) -> Result<Vec<Case>, String> {
        case::discover(&self.directory, &self.project)
    }

    fn recordings(&self) -> PathBuf {
        self.directory.join(&self.project.paths.recordings)
    }

    /// Where the recording of a case on a configuration is kept.
    pub fn recording_path(&self, case: &str, configuration: &str) -> PathBuf {
        self.recordings()
            .join(configuration)
            .join(format!("{case}.json"))
    }

    /// The recording there is, where there is one.
    pub fn committed(&self, case: &str, configuration: &str) -> Result<Option<Recording>, String> {
        let path = self.recording_path(case, configuration);
        match fs::read_to_string(&path) {
            Ok(text) => Recording::from_json(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(_) => Ok(None),
        }
    }

    /// Builds a case's stimulus, where the project says how.
    pub fn build(&self, case: &Case) -> Result<(), String> {
        if case.is_program() {
            return self.fetch_program(case);
        }
        let Some((program, args)) = self.project.cases.build.split_first() else {
            return if case.stimulus.is_file() {
                Ok(())
            } else {
                Err(format!(
                    "case {}: {} is not built, and oracle.toml gives no command to build it",
                    case.id,
                    case.stimulus.display()
                ))
            };
        };
        if let Some(parent) = case.stimulus.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let values = BTreeMap::from([
            ("source".to_string(), shown(&case.source)),
            ("stimulus".to_string(), shown(&case.stimulus)),
            ("case".to_string(), case.id.clone()),
            ("oracle".to_string(), shown(&self.directory)),
        ]);
        let args: Vec<String> = args
            .iter()
            .map(|arg| expand(arg, &values))
            .collect::<Result<_, _>>()?;
        let output = Command::new(expand(program, &values)?)
            .args(&args)
            .current_dir(&self.directory)
            .output()
            .map_err(|e| format!("case {}: {program}: {e}", case.id))?;
        if !output.status.success() || !case.stimulus.is_file() {
            let said = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "case {}: it did not build ({}): {}",
                case.id,
                output.status,
                said.trim()
            ));
        }
        Ok(())
    }

    /// The reference's media, each by its hash: what a recording says it
    /// came from. Each one's path becomes a `{media.NAME}` a host can be
    /// given.
    /// What a host's arguments are filled in with, but the media.
    fn values(
        &self,
        case: &Case,
        configuration: &str,
        resolved: &config::Configuration,
        scratch: &Path,
        output: &Path,
    ) -> BTreeMap<String, String> {
        let mut values = BTreeMap::from([
            ("stimulus".to_string(), shown(&case.stimulus)),
            ("output".to_string(), shown(output)),
            ("run".to_string(), shown(scratch)),
            ("oracle".to_string(), shown(&self.directory)),
            ("case".to_string(), case.id.clone()),
            ("configuration".to_string(), configuration.to_string()),
            (
                "with".to_string(),
                case.with.iter().map(|path| shown(path)).collect::<Vec<_>>().join(":"),
            ),
            (
                "timeline".to_string(),
                serde_json::to_string(&case.timeline()).expect("a timeline is JSON"),
            ),
        ]);
        for (name, value) in &resolved.options {
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string);
            values.insert(format!("option.{name}"), text);
        }
        values
    }

    /// A program case's media, its program and what it is handed with,
    /// fetched where they are not yet cached and held to their hashes.
    fn fetch_program(&self, case: &Case) -> Result<(), String> {
        let cache = self.directory.join(&self.project.paths.cache);
        let supplied = self.directory.join(&self.project.paths.supplied);
        let names = case.sidecar.program.iter().chain(&case.sidecar.with);
        for name in names {
            let media = self
                .project
                .media
                .get(name)
                .ok_or_else(|| format!("case {}: no media is called {name}", case.id))?;
            match media.check(name, &cache, &supplied) {
                State::Ready { .. } => {}
                State::Missing => {
                    media.fetch(name, &cache)?;
                }
                State::Wrong { path, found } => {
                    return Err(format!(
                        "case {}: media {name}, {}, is {found}, not what is pinned",
                        case.id,
                        path.display()
                    ));
                }
            }
        }
        Ok(())
    }

    fn media(
        &self,
        resolved: &config::Configuration,
        values: &mut BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>, String> {
        let cache = self.directory.join(&self.project.paths.cache);
        let supplied = self.directory.join(&self.project.paths.supplied);
        let mut identities = BTreeMap::new();
        for name in &resolved.media {
            match self.project.media[name].check(name, &cache, &supplied) {
                State::Ready {
                    path,
                    sha256,
                    version,
                } => {
                    values.insert(format!("media.{name}"), shown(&path));
                    let identity = match version {
                        Some(version) if sha256.is_empty() => format!("tool:{version}"),
                        _ => sha256,
                    };
                    identities.insert(name.clone(), identity);
                }
                State::Missing => {
                    return Err(format!(
                        "configuration {}: media {name} is missing",
                        resolved.name
                    ));
                }
                State::Wrong { path, found } => {
                    return Err(format!(
                        "configuration {}: media {name}, {}, is {found}, not what is pinned",
                        resolved.name,
                        path.display()
                    ));
                }
            }
        }
        Ok(identities)
    }

    /// A host's command: one of the project's own, where it is a path, is
    /// in the oracle's directory.
    fn command(&self, host: &config::Host) -> String {
        if host.command.contains('/') {
            shown(&self.directory.join(&host.command))
        } else {
            host.command.clone()
        }
    }

    /// A host's version, asked of it the first time and remembered.
    fn version(&self, name: &str, host: &config::Host, command: &str) -> Result<String, String> {
        let mut versions = self.versions.lock().expect("no run panics holding it");
        if let Some(version) = versions.get(name) {
            return Ok(version.clone());
        }
        let version = host_version(name, host, command)?;
        versions.insert(name.to_string(), version.clone());
        Ok(version)
    }

    /// Where a recording of this configuration comes from.
    fn reference(
        &self,
        resolved: &config::Configuration,
        identities: BTreeMap<String, String>,
        version: String,
    ) -> Reference {
        Reference {
            label: resolved.label.clone(),
            media: identities,
            installation: None,
            installed_by: None,
            placed_by: self.project.cases.placed_by.clone(),
            host: Host {
                name: resolved.host.clone(),
                version,
            },
            options: resolved
                .options
                .iter()
                .map(|(name, value)| {
                    let value = serde_json::to_value(value).expect("an option is JSON");
                    (name.clone(), value)
                })
                .collect(),
        }
    }

    /// Runs a case once on a configuration, from a scratch directory of the
    /// run's own.
    pub fn attempt(&self, case: &Case, configuration: &str, run: usize) -> Result<Attempt, String> {
        let resolved = self.project.resolve(configuration)?;
        let host = &self.project.host[&resolved.host];
        if host.driver != "command" {
            return Err(format!(
                "host {}: its driver, {}, is not one retroracle runs yet",
                resolved.host, host.driver
            ));
        }
        // The host plays a timeline, where it is given one.
        let plays = host.args.iter().any(|arg| arg.contains("{timeline}"));
        if !case.sidecar.timeline.is_empty() && !plays {
            return Err(format!(
                "case {}: it has a timeline, and host {} is given none to play",
                case.id, resolved.host
            ));
        }

        let scratch = self
            .directory
            .join(&self.project.paths.build)
            .join("runs")
            .join(format!(
                "{}@{configuration}.{run}",
                case.id.replace('/', "-")
            ));
        let _ = fs::remove_dir_all(&scratch);
        fs::create_dir_all(&scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
        let output = scratch.join("records.out");

        let mut values = self.values(case, configuration, &resolved, &scratch, &output);

        let identities = self.media(&resolved, &mut values)?;
        let command = self.command(host);
        let version = self.version(&resolved.host, host, &command)?;

        let mut run = Run::new(&command, &scratch.join("host.log"));
        run.args = host
            .args
            .iter()
            .map(|arg| expand(arg, &values))
            .collect::<Result<_, _>>()?;
        run.directory = Some(self.directory.clone());
        run.records = Some(output.clone());
        if let Some(seconds) = case.sidecar.timeout.or(host.timeout) {
            run.timeout = Duration::try_from_secs_f64(seconds)
                .map_err(|e| format!("case {}: a timeout of {seconds}: {e}", case.id))?;
        }
        let ran = run
            .run()
            .map_err(|e| format!("host {}: {}: {e}", resolved.host, host.command))?;

        let written = fs::read(&output).unwrap_or_default();
        let outcome = match (wire::parse(&written, resolved.encoding), ran.ended) {
            (Ok(records), _) => Outcome::Complete(Box::new(Recording {
                oracle: SCHEMA,
                case: case.id.clone(),
                case_hash: case.hash()?,
                configuration: configuration.to_string(),
                reference: self.reference(&resolved, identities, version),
                recorder: crate::VERSION.to_string(),
                timeline: case.timeline(),
                observations: BTreeMap::from([(
                    "records".to_string(),
                    Observation::records(&records),
                )]),
            })),
            (Err(WireError::Silent | WireError::Truncated { .. }), Ended::TimedOut) => {
                Outcome::Timeout
            }
            (Err(WireError::Silent | WireError::Truncated { .. }), Ended::Exited(code))
                if code != Some(0) =>
            {
                Outcome::HostFailed { code }
            }
            (Err(WireError::Silent), _) => Outcome::Silent,
            (Err(WireError::Truncated { records }), _) => Outcome::Truncated { records },
            (Err(error), _) => Outcome::Invalid(error),
        };

        if matches!(outcome, Outcome::Complete(_)) {
            let _ = fs::remove_dir_all(&scratch);
        }
        Ok(Attempt {
            outcome,
            scratch,
            log_tail: ran.log_tail,
        })
    }

    /// Records a case on a configuration: builds it, asks the reference
    /// `runs` times, and writes the recording where every answer was the
    /// same and `write` is set. Where `runs` is not said, a case that has no
    /// recording is asked twice, and one that has, once.
    pub fn record(
        &self,
        case: &Case,
        configuration: &str,
        runs: Option<usize>,
        write: bool,
    ) -> Result<Recorded, String> {
        self.build(case)?;
        self.record_built(case, configuration, runs, write)
    }

    /// The same, of a case whose stimulus is built already: what several
    /// configurations of one case, recorded at once, each do.
    pub fn record_built(
        &self,
        case: &Case,
        configuration: &str,
        runs: Option<usize>,
        write: bool,
    ) -> Result<Recorded, String> {
        let committed = self.committed(&case.id, configuration)?;
        let runs = runs
            .unwrap_or(if committed.is_some() { 1 } else { 2 })
            .max(1);

        let mut first: Option<Box<Recording>> = None;
        for run in 1..=runs {
            let attempt = self.attempt(case, configuration, run)?;
            let Outcome::Complete(recording) = attempt.outcome else {
                return Ok(Recorded::Failed(attempt));
            };
            match &first {
                Some(first) if **first != *recording => {
                    return Ok(Recorded::Unstable {
                        differences: changes(first, &recording),
                    });
                }
                Some(_) => {}
                None => first = Some(recording),
            }
        }
        let recording = first.expect("at least one run");

        let before = match &committed {
            None => Before::Nothing,
            Some(committed) => match changes(committed, &recording) {
                changed if changed.is_empty() => Before::Same,
                changed => Before::Changed(changed),
            },
        };
        let written = write && before != Before::Same;
        if written {
            let path = self.recording_path(&case.id, configuration);
            let parent = path.parent().expect("a recording is in a directory");
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            fs::write(&path, recording.to_canonical_json())
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(Recorded::Stable {
            recording,
            runs,
            before,
            written,
        })
    }

    /// Where each case stands on each of its configurations, building
    /// nothing; and the recordings that are no case's.
    #[allow(clippy::type_complexity)]
    pub fn status(&self) -> Result<(Vec<(String, String, Status)>, Vec<PathBuf>), String> {
        let mut statuses = Vec::new();
        for case in self.cases()? {
            for configuration in case.configurations(&self.project)? {
                let status = match (self.committed(&case.id, &configuration)?, case.hash()) {
                    (None, _) => Status::Missing,
                    (Some(_), Err(_)) => Status::Unbuilt,
                    (Some(recording), Ok(hash)) if recording.case_hash == hash => Status::Recorded,
                    (Some(_), Ok(_)) => Status::Stale,
                };
                statuses.push((case.id.clone(), configuration, status));
            }
        }

        let recordings = self.recordings();
        let orphans = case::walk(&recordings, "json")
            .into_iter()
            .filter(|path| {
                let known = case::id_of(&recordings, path).and_then(|id| {
                    let (configuration, case) = id.split_once('/')?;
                    statuses
                        .iter()
                        .any(|(c, on, _)| c == case && on == configuration)
                        .then_some(())
                });
                known.is_none()
            })
            .collect();
        Ok((statuses, orphans))
    }
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Fills in the `{names}` of a command's argument, the innermost first, so
/// that one name may be made of another: `{media.{option.rom}}`. A name
/// nothing has is refused: an argument silently left empty is a run of
/// something else.
fn expand(text: &str, values: &BTreeMap<String, String>) -> Result<String, String> {
    // A value is put in with its own braces stood for by characters no name
    // has, so that only a name is filled in again, a value never read for
    // names: a timeline's JSON is a value.
    const OPEN: char = '\u{E000}';
    const CLOSE: char = '\u{E001}';
    let mut out = text.to_string();
    loop {
        let Some(close) = out.find('}') else {
            return if out.contains('{') {
                Err(format!("{text}: a brace that is not closed"))
            } else {
                Ok(out.replace(OPEN, "{").replace(CLOSE, "}"))
            };
        };
        let Some(open) = out[..close].rfind('{') else {
            return Err(format!("{text}: a brace that is not opened"));
        };
        let name = &out[open + 1..close];
        let value = values
            .get(name)
            .ok_or_else(|| format!("{text}: nothing is called {{{name}}}"))?
            .replace('{', &OPEN.to_string())
            .replace('}', &CLOSE.to_string());
        out.replace_range(open..=close, &value);
    }
}

/// The version a recording gives its host: the one pinned, checked against
/// what the host says where it can be asked.
fn host_version(name: &str, host: &config::Host, command: &str) -> Result<String, String> {
    let Some(args) = &host.version_args else {
        return Ok(host
            .version
            .clone()
            .unwrap_or_else(|| "unpinned".to_string()));
    };
    let said = media::tool_version(command, args)
        .ok_or_else(|| format!("host {name}: {} cannot be run", host.command))?;
    match &host.version {
        Some(pinned) if said.contains(pinned.as_str()) => Ok(pinned.clone()),
        Some(pinned) => Err(format!(
            "host {name}: it is {said}, and the recordings are pinned to {pinned}"
        )),
        None => Ok(said),
    }
}

/// What differs between two recordings of one case, by observation and
/// record. The recorder's own version is not a difference.
pub fn changes(before: &Recording, after: &Recording) -> Vec<String> {
    let mut found = Vec::new();
    if before.case_hash != after.case_hash {
        found.push("the case is not the one that was recorded".to_string());
    }
    if before.reference != after.reference {
        found.push("the reference is not the one that was recorded".to_string());
    }
    if before.timeline != after.timeline {
        found.push("the timeline is not the one that was recorded".to_string());
    }
    for observed in compare(before, &after.observations).observations {
        for entry in observed.entries {
            let mut what = observed.name.clone();
            if let (Some(function), Some(args)) = (&entry.function, &entry.args) {
                what = format!("{what}: {function}({args})");
                if entry.nth > 0 {
                    what = format!("{what} #{}", entry.nth + 1);
                }
            }
            let was = entry.expected.unwrap_or_default();
            let is = entry.actual.unwrap_or_default();
            match entry.outcome {
                Compared::Agreed => {}
                Compared::Disagreed => found.push(format!("{what}: {was} became {is}")),
                Compared::Missing => found.push(format!("{what}: {was} is gone")),
                Compared::Extra => found.push(format!("{what}: {is} is new")),
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_filled_in() {
        let values = BTreeMap::from([
            ("stimulus".to_string(), "/p/rectops.prc".to_string()),
            ("option.driver".to_string(), "palmiii".to_string()),
        ]);
        assert_eq!(
            expand("{option.driver}:{stimulus}!", &values).unwrap(),
            "palmiii:/p/rectops.prc!"
        );
        assert_eq!(expand("-nothrottle", &values).unwrap(), "-nothrottle");
        assert!(
            expand("{output}", &values)
                .unwrap_err()
                .contains("nothing is called {output}")
        );
        assert!(
            expand("{stimulus", &values)
                .unwrap_err()
                .contains("not closed")
        );
        assert!(
            expand("stimulus}", &values)
                .unwrap_err()
                .contains("not opened")
        );

        // One name made of another.
        let values = BTreeMap::from([
            ("option.rom".to_string(), "rom-iii-30".to_string()),
            ("media.rom-iii-30".to_string(), "/cache/rom".to_string()),
        ]);
        assert_eq!(
            expand("{media.{option.rom}}", &values).unwrap(),
            "/cache/rom"
        );
    }

    #[test]
    fn a_host_is_held_to_its_version() {
        let host = |version_args: Option<&str>, version: Option<&str>| config::Host {
            driver: "command".into(),
            command: "cargo".into(),
            args: Vec::new(),
            version_args: version_args.map(|arg| vec![arg.to_string()]),
            version: version.map(str::to_string),
            timeout: None,
        };
        assert_eq!(
            host_version("h", &host(None, None), "cargo").unwrap(),
            "unpinned"
        );
        assert_eq!(
            host_version("h", &host(None, Some("1.0")), "cargo").unwrap(),
            "1.0"
        );
        assert_eq!(
            host_version("h", &host(Some("--version"), Some("cargo ")), "cargo").unwrap(),
            "cargo "
        );
        assert!(
            host_version("h", &host(Some("--version"), None), "cargo")
                .unwrap()
                .starts_with("cargo ")
        );
        assert!(
            host_version("h", &host(Some("--version"), Some("0.0.0-never")), "cargo")
                .unwrap_err()
                .contains("pinned to 0.0.0-never")
        );
    }
}
