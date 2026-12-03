//! A recording: the reference's observations for one case on one
//! configuration, with enough of where it came from to rebuild the reference
//! and ask again (`SPEC.md`, 8).
//!
//! A recording is canonical JSON -- sorted keys, fixed indentation, no time
//! of day -- so that two recordings of the same thing are the same bytes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hash;
use crate::wire::Record;

/// The schema's version: the `oracle` field of every recording.
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recording {
    pub oracle: u32,
    /// The case's name: what gaps, the report and the knowledge base cite.
    pub case: String,
    /// The hash of everything that decides what the reference is asked.
    pub case_hash: String,
    pub configuration: String,
    pub reference: Reference,
    /// The version of the recorder that wrote this.
    pub recorder: String,
    /// The scripted input, as it was played.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<Value>,
    pub observations: BTreeMap<String, Observation>,
}

/// Where a recording came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reference {
    /// For people: "Windows 3.1 (Retail), VGA, standard mode".
    pub label: String,
    /// Each piece of media, by its name in the project's manifest, and its
    /// `sha256:` hash.
    pub media: BTreeMap<String, String>,
    /// The hash of the installation's fingerprint, where there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installation: Option<String>,
    /// How the installation was made: `vendor` (the maker's own installer)
    /// or `recipe` (ours, doing what theirs does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_by: Option<String>,
    /// How the stimulus reached the reference, where that is not the way a
    /// person's would: `injected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed_by: Option<String>,
    pub host: Host,
    /// The host's options that decide what is observed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub name: String,
    pub version: String,
}

/// What kind of thing came back (`SPEC.md`, 7.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Records,
    Exit,
    Stream,
    File,
    Tree,
    Screen,
    Trace,
    Timing,
    Verdict,
}

/// How an observation is kept, mostly by what may be committed
/// (`SPEC.md`, 7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Storage {
    /// The content itself.
    #[default]
    Full,
    /// Its size and SHA-256: the bytes are not ours to commit, or too many.
    Hash,
    /// What a named reducer made of it.
    Reduced,
}

/// Whether a difference fails the case (`SPEC.md`, 7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Gating,
    /// Reported and counted, and it does not fail.
    Advisory,
}

impl Level {
    // serde's `skip_serializing_if` hands a reference.
    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_gating(&self) -> bool {
        *self == Self::Gating
    }
}

/// One named thing that came back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub kind: Kind,
    pub storage: Storage,
    #[serde(default, skip_serializing_if = "Level::is_gating")]
    pub level: Level,
    /// The content, where storage is `full` or `reduced`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The reducer and its version, where storage is `reduced`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reducer: Option<String>,
}

impl Observation {
    fn full(kind: Kind, value: Value) -> Self {
        Self {
            kind,
            storage: Storage::Full,
            level: Level::Gating,
            value: Some(value),
            size: None,
            sha256: None,
            reducer: None,
        }
    }

    /// A probe's records.
    pub fn records(records: &[Record]) -> Self {
        Self::full(
            Kind::Records,
            serde_json::to_value(records).expect("records are JSON"),
        )
    }

    /// An exit code.
    pub fn exit(code: i64) -> Self {
        Self::full(Kind::Exit, Value::from(code))
    }

    /// A stream's text, kept whole.
    pub fn text(text: &str) -> Self {
        Self::full(Kind::Stream, Value::from(text))
    }

    /// Bytes kept as their size and hash only.
    pub fn hashed(kind: Kind, bytes: &[u8]) -> Self {
        Self {
            kind,
            storage: Storage::Hash,
            level: Level::Gating,
            value: None,
            size: Some(bytes.len() as u64),
            sha256: Some(hash::sha256(bytes)),
            reducer: None,
        }
    }

    /// The same, reported and not held.
    #[must_use]
    pub fn advisory(mut self) -> Self {
        self.level = Level::Advisory;
        self
    }

    /// The records of a records observation.
    pub fn as_records(&self) -> Option<Vec<Record>> {
        match (self.kind, &self.value) {
            (Kind::Records, Some(value)) => serde_json::from_value(value.clone()).ok(),
            _ => None,
        }
    }
}

impl Recording {
    /// Reads a recording, refusing a schema this does not know.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let recording: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if recording.oracle != SCHEMA {
            return Err(format!(
                "schema {} is not one this reads ({SCHEMA})",
                recording.oracle
            ));
        }
        Ok(recording)
    }

    /// The recording as it is committed: keys sorted, two spaces, a final
    /// newline. The same recording is always the same bytes.
    pub fn to_canonical_json(&self) -> String {
        // A `Value`'s objects are sorted maps, which is what sorts the keys.
        let value = serde_json::to_value(self).expect("a recording is JSON");
        let mut text = serde_json::to_string_pretty(&value).expect("a value is JSON");
        text.push('\n');
        text
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample(records: &[Record]) -> Recording {
        Recording {
            oracle: SCHEMA,
            case: "rectangle/rectops".into(),
            case_hash: hash::sha256(b"the probe's binary"),
            configuration: "iii-30".into(),
            reference: Reference {
                label: "Palm III, Palm OS 3.0".into(),
                media: BTreeMap::from([("rom-iii-30".to_string(), hash::sha256(b"a ROM"))]),
                installation: None,
                installed_by: None,
                placed_by: Some("injected".into()),
                host: Host {
                    name: "mame".into(),
                    version: "0.264".into(),
                },
                options: BTreeMap::from([("ramsize".to_string(), Value::from("2M"))]),
            },
            recorder: env!("CARGO_PKG_VERSION").into(),
            timeline: Vec::new(),
            observations: BTreeMap::from([("records".to_string(), Observation::records(records))]),
        }
    }

    #[test]
    fn canonical_and_read_back() {
        let recording = sample(&[Record::new("sect", "overlap", "0,5:5:5:5")]);
        let text = recording.to_canonical_json();

        assert_eq!(Recording::from_json(&text).unwrap(), recording);
        assert_eq!(
            Recording::from_json(&text).unwrap().to_canonical_json(),
            text
        );
        assert!(text.ends_with("}\n"));
        // Sorted: `case` before `caseHash` before `configuration`, and so on.
        let at = |key: &str| {
            text.find(&format!("\n  \"{key}\""))
                .unwrap_or_else(|| panic!("{key}"))
        };
        let keys = [
            "case",
            "caseHash",
            "configuration",
            "observations",
            "oracle",
            "recorder",
            "reference",
        ];
        assert!(keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])));
        // What is empty or the default is not written.
        assert!(
            !text.contains("timeline") && !text.contains("level") && !text.contains("installation")
        );
    }

    #[test]
    fn what_is_refused() {
        let mut recording = sample(&[]);
        recording.oracle = 2;
        assert!(
            Recording::from_json(&recording.to_canonical_json())
                .unwrap_err()
                .contains("schema 2")
        );

        let unknown = sample(&[]).to_canonical_json().replacen(
            "\"case\"",
            "\"probe\": \"x\",\n  \"case\"",
            1,
        );
        assert!(
            Recording::from_json(&unknown)
                .unwrap_err()
                .contains("unknown field")
        );
    }

    #[test]
    fn kinds_of_observation() {
        let hashed = Observation::hashed(Kind::File, b"an object file").advisory();
        let text = serde_json::to_string(&hashed).unwrap();
        assert!(text.contains("\"storage\":\"hash\"") && text.contains("\"level\":\"advisory\""));
        assert_eq!(hashed.size, Some(14));
        assert!(hashed.sha256.unwrap().starts_with("sha256:"));

        let records = [Record::new("a", "b", "c")];
        assert_eq!(
            Observation::records(&records).as_records().unwrap(),
            records
        );
        assert_eq!(Observation::exit(0).as_records(), None);
    }
}
