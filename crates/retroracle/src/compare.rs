//! Holding a subject's observations to a recording's (`SPEC.md`, 10).
//!
//! A project supplies observations and never writes a comparer of its own.
//! Comparison is exact: any tolerance is a comparator a case declares
//! (`SPEC.md`, 7.4), and none is built yet.

use std::collections::BTreeMap;

use crate::recording::{Level, Observation, Recording};
use crate::wire::Record;

/// What became of one record, or of one whole observation that is not
/// records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Agreed,
    Disagreed,
    /// The reference has it and the subject does not.
    Missing,
    /// The subject has it and the reference does not.
    Extra,
}

/// One thing compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The record's function and arguments; `None` for an observation that
    /// is not records, which is one entry whole.
    pub function: Option<String>,
    pub args: Option<String>,
    /// Which of the records of that function and those arguments, from 0.
    pub nth: usize,
    pub outcome: Outcome,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

/// One observation compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
    pub name: String,
    pub level: Level,
    pub entries: Vec<Entry>,
}

impl Observed {
    pub fn agreed(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.outcome == Outcome::Agreed)
            .count()
    }
}

/// A subject's run of one case, compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub case: String,
    pub configuration: String,
    pub observations: Vec<Observed>,
}

impl Comparison {
    /// Every entry of a gating observation that did not agree.
    pub fn differences(&self) -> impl Iterator<Item = (&Observed, &Entry)> {
        self.observations
            .iter()
            .filter(|observed| observed.level == Level::Gating)
            .flat_map(|observed| observed.entries.iter().map(move |entry| (observed, entry)))
            .filter(|(_, entry)| entry.outcome != Outcome::Agreed)
    }
}

/// Pairs records by function, arguments and occurrence, as WinLoom and
/// AmiLoom do: a record put in or left out misaligns only its own kind.
/// The reference's come first, in their order; then what only the subject
/// has.
pub fn records(expected: &[Record], actual: &[Record]) -> Vec<Entry> {
    type Key<'a> = (&'a str, &'a str);

    let mut theirs: BTreeMap<Key, Vec<&Record>> = BTreeMap::new();
    for record in actual {
        theirs
            .entry((&record.function, &record.args))
            .or_default()
            .push(record);
    }

    let mut seen: BTreeMap<Key, usize> = BTreeMap::new();
    let mut entries = Vec::with_capacity(expected.len());
    for record in expected {
        let key = (record.function.as_str(), record.args.as_str());
        let nth = *seen.entry(key).and_modify(|n| *n += 1).or_insert(0);
        let found = theirs.get(&key).and_then(|records| records.get(nth));
        entries.push(Entry {
            function: Some(record.function.clone()),
            args: Some(record.args.clone()),
            nth,
            outcome: match found {
                Some(found) if found.result == record.result => Outcome::Agreed,
                Some(_) => Outcome::Disagreed,
                None => Outcome::Missing,
            },
            expected: Some(record.result.clone()),
            actual: found.map(|found| found.result.clone()),
        });
    }

    let mut extra: BTreeMap<Key, usize> = BTreeMap::new();
    for record in actual {
        let key = (record.function.as_str(), record.args.as_str());
        let nth = *extra.entry(key).and_modify(|n| *n += 1).or_insert(0);
        if nth >= seen.get(&key).map_or(0, |n| n + 1) {
            entries.push(Entry {
                function: Some(record.function.clone()),
                args: Some(record.args.clone()),
                nth,
                outcome: Outcome::Extra,
                expected: None,
                actual: Some(record.result.clone()),
            });
        }
    }
    entries
}

/// How an observation that is not records is shown where it differs.
fn shown(observation: &Observation) -> String {
    match (&observation.value, &observation.sha256, observation.size) {
        (Some(value), _, _) => value.to_string(),
        (None, Some(sha256), Some(size)) => format!("{size} bytes, {sha256}"),
        _ => "nothing".to_string(),
    }
}

fn whole(
    outcome: Outcome,
    expected: Option<&Observation>,
    actual: Option<&Observation>,
) -> Vec<Entry> {
    vec![Entry {
        function: None,
        args: None,
        nth: 0,
        outcome,
        expected: expected.map(shown),
        actual: actual.map(shown),
    }]
}

/// Holds a subject's observations to a recording's.
pub fn compare(recording: &Recording, subject: &BTreeMap<String, Observation>) -> Comparison {
    let mut observations = Vec::new();

    for (name, expected) in &recording.observations {
        let actual = subject.get(name);
        let entries = match (
            expected.as_records(),
            actual.and_then(Observation::as_records),
        ) {
            (Some(expected), Some(actual)) => records(&expected, &actual),
            (Some(expected), None) => records(&expected, &[]),
            (None, _) => match actual {
                Some(actual) if same(expected, actual) => {
                    whole(Outcome::Agreed, Some(expected), Some(actual))
                }
                Some(actual) => whole(Outcome::Disagreed, Some(expected), Some(actual)),
                None => whole(Outcome::Missing, Some(expected), None),
            },
        };
        observations.push(Observed {
            name: name.clone(),
            level: expected.level,
            entries,
        });
    }

    for (name, actual) in subject {
        if !recording.observations.contains_key(name) {
            let entries = match actual.as_records() {
                Some(actual) => records(&[], &actual),
                None => whole(Outcome::Extra, None, Some(actual)),
            };
            observations.push(Observed {
                name: name.clone(),
                level: Level::Gating,
                entries,
            });
        }
    }

    Comparison {
        case: recording.case.clone(),
        configuration: recording.configuration.clone(),
        observations,
    }
}

/// Whether two observations that are not records are the same: by content,
/// or by size and hash. The level is the recording's to say, not part of it.
fn same(expected: &Observation, actual: &Observation) -> bool {
    expected.kind == actual.kind
        && expected.value == actual.value
        && expected.size == actual.size
        && expected.sha256 == actual.sha256
        && expected.reducer == actual.reducer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::Kind;
    use crate::recording::tests::sample;

    fn outcomes(entries: &[Entry]) -> Vec<(&str, &str, usize, Outcome)> {
        entries
            .iter()
            .map(|e| {
                (
                    e.function.as_deref().unwrap(),
                    e.args.as_deref().unwrap(),
                    e.nth,
                    e.outcome,
                )
            })
            .collect()
    }

    #[test]
    fn records_are_paired_by_what_they_ask() {
        let expected = [
            Record::new("sect", "overlap", "1"),
            Record::new("sect", "apart", "0"),
            Record::new("inset", "by 2", "0,2"),
        ];
        // The subject put a record in at the front and got one wrong.
        let actual = [
            Record::new("extra", "", "9"),
            Record::new("sect", "overlap", "1"),
            Record::new("sect", "apart", "1"),
            Record::new("inset", "by 2", "0,2"),
        ];
        assert_eq!(
            outcomes(&records(&expected, &actual)),
            [
                ("sect", "overlap", 0, Outcome::Agreed),
                ("sect", "apart", 0, Outcome::Disagreed),
                ("inset", "by 2", 0, Outcome::Agreed),
                ("extra", "", 0, Outcome::Extra),
            ]
        );
    }

    #[test]
    fn the_same_question_asked_twice() {
        let expected = [
            Record::new("tick", "", "1"),
            Record::new("tick", "", "2"),
            Record::new("tick", "", "3"),
        ];
        let fewer = [Record::new("tick", "", "1"), Record::new("tick", "", "9")];
        assert_eq!(
            outcomes(&records(&expected, &fewer)),
            [
                ("tick", "", 0, Outcome::Agreed),
                ("tick", "", 1, Outcome::Disagreed),
                ("tick", "", 2, Outcome::Missing)
            ]
        );
        let more = [expected.to_vec(), vec![Record::new("tick", "", "4")]].concat();
        assert_eq!(
            outcomes(&records(&expected, &more))[3],
            ("tick", "", 3, Outcome::Extra)
        );
    }

    #[test]
    fn a_whole_run() {
        let mut recording = sample(&[Record::new("sect", "overlap", "1")]);
        recording
            .observations
            .insert("exit".into(), Observation::exit(0));
        recording.observations.insert(
            "stdout".into(),
            Observation::hashed(Kind::Stream, b"banner").advisory(),
        );

        let agreeing = BTreeMap::from([
            (
                "records".to_string(),
                Observation::records(&[Record::new("sect", "overlap", "1")]),
            ),
            ("exit".to_string(), Observation::exit(0)),
            (
                "stdout".to_string(),
                Observation::hashed(Kind::Stream, b"banner"),
            ),
        ]);
        assert_eq!(compare(&recording, &agreeing).differences().count(), 0);

        // A different banner is advisory; a different exit code and a file
        // nobody asked for are not; and no records at all is every record
        // missing.
        let differing = BTreeMap::from([
            ("exit".to_string(), Observation::exit(1)),
            (
                "stdout".to_string(),
                Observation::hashed(Kind::Stream, b"another banner"),
            ),
            (
                "HELLO.MAP".to_string(),
                Observation::hashed(Kind::File, b"map"),
            ),
        ]);
        let comparison = compare(&recording, &differing);
        let found: Vec<_> = comparison
            .differences()
            .map(|(o, e)| (o.name.as_str(), e.outcome))
            .collect();
        assert_eq!(
            found,
            [
                ("exit", Outcome::Disagreed),
                ("records", Outcome::Missing),
                ("HELLO.MAP", Outcome::Extra)
            ]
        );
        let stdout = comparison
            .observations
            .iter()
            .find(|o| o.name == "stdout")
            .unwrap();
        assert_eq!((stdout.level, stdout.agreed()), (Level::Advisory, 0));
    }
}
