//! Known differences, as data, and the ratchet that makes the list only
//! shrink (`SPEC.md`, 11).
//!
//! ```toml
//! [[gap]]
//! case   = "quickdraw/copybits"
//! where  = { function = "scale" }
//! kind   = "gap"
//! agree  = "5/7"
//! reason = "As stretch:cols: the two copies 48 wide"
//! ```

use std::fmt;

use serde::Deserialize;

use crate::compare::{Comparison, Entry, Observed, Outcome};

/// What an excused difference is, and so whose it is to mend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The subject is wrong; to be mended.
    Gap,
    /// The subject differs on purpose. Needs `direction` and `cite`.
    Divergence,
    /// The difference is the host's or the boot's, not the system's.
    Artefact,
    /// The reference does not answer the same way twice.
    Unstable,
    /// The reference's answer is believed wrong.
    Revoked,
}

/// Which of a case's entries a gap covers. What is not said covers all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Where {
    pub observation: Option<String>,
    pub function: Option<String>,
    /// The arguments, whole; or their beginning, where this ends in `*`.
    pub args: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    pub case: String,
    /// The configuration, where the gap is one's alone.
    pub configuration: Option<String>,
    #[serde(default, rename = "where")]
    pub covers: Where,
    pub kind: Kind,
    /// How many of the entries it covers agree, as `agreed/total`.
    pub agree: Option<String>,
    pub reason: String,
    pub direction: Option<String>,
    pub cite: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gaps {
    #[serde(default, rename = "gap")]
    pub gaps: Vec<Gap>,
}

/// What fails a run (`SPEC.md`, 11.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// A difference no gap covers.
    Unexcused {
        observation: String,
        function: Option<String>,
        args: Option<String>,
        nth: usize,
        outcome: Outcome,
    },
    /// A gap whose entries now all agree: it is to be taken out.
    NowAgrees { gap: usize },
    /// A gap whose count has changed, for better or worse.
    CountChanged {
        gap: usize,
        was: String,
        now: String,
    },
    /// A gap of several entries that gives no count.
    CountMissing { gap: usize, now: String },
    /// A gap that covers nothing of the case it names.
    CoversNothing { gap: usize },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unexcused {
                observation,
                function,
                args,
                nth,
                outcome,
            } => {
                write!(f, "{observation}")?;
                if let (Some(function), Some(args)) = (function, args) {
                    write!(f, ": {function}({args})")?;
                    if *nth > 0 {
                        write!(f, " #{}", nth + 1)?;
                    }
                }
                write!(f, ": {outcome:?}, and no gap covers it")
            }
            Self::NowAgrees { gap } => {
                write!(f, "gap {gap}: everything it covers agrees; take it out")
            }
            Self::CountChanged { gap, was, now } => {
                write!(f, "gap {gap}: {was} agreed, and now {now}")
            }
            Self::CountMissing { gap, now } => write!(
                f,
                "gap {gap}: covers several entries and gives no count ({now})"
            ),
            Self::CoversNothing { gap } => write!(f, "gap {gap}: covers nothing of its case"),
        }
    }
}

impl Gaps {
    /// Reads a gaps file, refusing an entry that is not whole.
    pub fn parse(text: &str) -> Result<Self, String> {
        let gaps: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        for (index, gap) in gaps.gaps.iter().enumerate() {
            if gap.reason.trim().is_empty() {
                return Err(format!("gap {index} ({}): no reason", gap.case));
            }
            if gap.kind == Kind::Divergence && (gap.direction.is_none() || gap.cite.is_none()) {
                return Err(format!(
                    "gap {index} ({}): a divergence says its direction and cites where it is written",
                    gap.case
                ));
            }
            if let Some(agree) = &gap.agree {
                let whole = agree
                    .split_once('/')
                    .is_some_and(|(a, b)| a.parse::<usize>().is_ok() && b.parse::<usize>().is_ok());
                if !whole {
                    return Err(format!(
                        "gap {index} ({}): agree is \"{agree}\", not agreed/total",
                        gap.case
                    ));
                }
            }
        }
        Ok(gaps)
    }

    /// The gaps that name a case nothing ran: each is a problem of the whole
    /// run's, which only the caller, who knows every case, can find.
    pub fn naming_no_case<'a>(&'a self, cases: &[&str]) -> impl Iterator<Item = (usize, &'a Gap)> {
        self.gaps
            .iter()
            .enumerate()
            .filter(move |(_, gap)| !cases.contains(&gap.case.as_str()))
    }

    /// Judges one case's comparison: what in it fails the run.
    pub fn judge(&self, comparison: &Comparison) -> Vec<Problem> {
        let mine: Vec<(usize, &Gap)> = self
            .gaps
            .iter()
            .enumerate()
            .filter(|(_, gap)| gap.case == comparison.case)
            .filter(|(_, gap)| {
                gap.configuration
                    .as_ref()
                    .is_none_or(|c| *c == comparison.configuration)
            })
            .collect();

        let mut problems = Vec::new();
        for (observed, entry) in comparison.differences() {
            if !mine
                .iter()
                .any(|(_, gap)| gap.covers.covers(observed, entry))
            {
                problems.push(Problem::Unexcused {
                    observation: observed.name.clone(),
                    function: entry.function.clone(),
                    args: entry.args.clone(),
                    nth: entry.nth,
                    outcome: entry.outcome,
                });
            }
        }

        for (index, gap) in mine {
            let covered: Vec<&Entry> = comparison
                .observations
                .iter()
                .flat_map(|observed| {
                    observed
                        .entries
                        .iter()
                        .filter(move |entry| gap.covers.covers(observed, entry))
                })
                .collect();
            let agreed = covered
                .iter()
                .filter(|entry| entry.outcome == Outcome::Agreed)
                .count();
            let now = format!("{agreed}/{}", covered.len());

            if covered.is_empty() {
                problems.push(Problem::CoversNothing { gap: index });
            } else if agreed == covered.len() {
                problems.push(Problem::NowAgrees { gap: index });
            } else {
                match &gap.agree {
                    Some(was) if *was != now => problems.push(Problem::CountChanged {
                        gap: index,
                        was: was.clone(),
                        now,
                    }),
                    None if covered.len() > 1 && gap.kind == Kind::Gap => {
                        problems.push(Problem::CountMissing { gap: index, now });
                    }
                    _ => {}
                }
            }
        }
        problems
    }
}

impl Where {
    fn covers(&self, observed: &Observed, entry: &Entry) -> bool {
        let observation = self
            .observation
            .as_ref()
            .is_none_or(|name| *name == observed.name);
        let function = self
            .function
            .as_ref()
            .is_none_or(|f| entry.function.as_ref() == Some(f));
        let args = self.args.as_ref().is_none_or(|wanted| {
            entry
                .args
                .as_ref()
                .is_some_and(|args| match wanted.strip_suffix('*') {
                    Some(prefix) => args.starts_with(prefix),
                    None => args == wanted,
                })
        });
        observation && function && args
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::compare::compare;
    use crate::recording::Observation;
    use crate::recording::tests::sample;
    use crate::wire::Record;

    /// Seven `scale` records and one `copy`; the subject gets `wrong` of the
    /// `scale` ones wrong, and `copy` wrong if asked.
    fn run(wrong: usize, copy_wrong: bool) -> Comparison {
        let mut expected: Vec<Record> = (0..7)
            .map(|n| Record::new("scale", &format!("case {n}"), "ok"))
            .collect();
        expected.push(Record::new("copy", "plain", "ok"));
        let mut actual = expected.clone();
        for record in actual.iter_mut().take(wrong) {
            record.result = "off by one".into();
        }
        if copy_wrong {
            actual[7].result = "wrong".into();
        }
        let subject = BTreeMap::from([("records".to_string(), Observation::records(&actual))]);
        compare(&sample(&expected), &subject)
    }

    fn gaps(agree: &str) -> Gaps {
        Gaps::parse(&format!(
            r#"
            [[gap]]
            case = "rectangle/rectops"
            where = {{ function = "scale" }}
            kind = "gap"
            {agree}
            reason = "The two copies 48 wide"
            "#
        ))
        .unwrap()
    }

    #[test]
    fn a_gap_excuses_what_it_covers_and_no_more() {
        assert_eq!(gaps("agree = \"5/7\"").judge(&run(2, false)), []);

        // A difference outside the gap's function is not excused by it.
        let problems = gaps("agree = \"5/7\"").judge(&run(2, true));
        assert!(
            matches!(&problems[..], [Problem::Unexcused { function: Some(f), .. }] if f == "copy")
        );

        // And with no gaps at all, every difference fails.
        assert_eq!(Gaps::default().judge(&run(2, false)).len(), 2);
        assert_eq!(Gaps::default().judge(&run(0, false)), []);
    }

    #[test]
    fn the_list_only_shrinks() {
        // Mended: the gap is to be taken out.
        assert_eq!(
            gaps("agree = \"5/7\"").judge(&run(0, false)),
            [Problem::NowAgrees { gap: 0 }]
        );
        // Better, and worse: the count is to be written again, and the diff
        // shows which.
        assert_eq!(
            gaps("agree = \"5/7\"").judge(&run(1, false)),
            [Problem::CountChanged {
                gap: 0,
                was: "5/7".into(),
                now: "6/7".into()
            }]
        );
        assert_eq!(
            gaps("agree = \"5/7\"").judge(&run(3, false)),
            [Problem::CountChanged {
                gap: 0,
                was: "5/7".into(),
                now: "4/7".into()
            }]
        );
        // A gap of several records that does not count them hides a
        // worsening, and is refused.
        assert_eq!(
            gaps("").judge(&run(2, false)),
            [Problem::CountMissing {
                gap: 0,
                now: "5/7".into()
            }]
        );
    }

    #[test]
    fn where_a_gap_reaches() {
        let narrowed = Gaps::parse(
            r#"
            [[gap]]
            case = "rectangle/rectops"
            where = { function = "scale", args = "case 0" }
            kind = "artefact"
            reason = "The host's, not the system's"

            [[gap]]
            case = "rectangle/rectops"
            configuration = "iiic-40"
            kind = "gap"
            reason = "Another configuration's: not this run's"

            [[gap]]
            case = "another/case"
            kind = "gap"
            reason = "Another case's"

            [[gap]]
            case = "rectangle/rectops"
            where = { function = "missing" }
            kind = "gap"
            reason = "Names a function the case has not"
            "#,
        )
        .unwrap();

        // Only `case 0` is excused; `case 1` is not. The gap for a function
        // the case lacks is itself a problem.
        let problems = narrowed.judge(&run(2, false));
        assert!(
            matches!(&problems[..], [Problem::Unexcused { args: Some(a), .. }, Problem::CoversNothing { gap: 3 }] if a == "case 1")
        );

        let named: Vec<usize> = narrowed
            .naming_no_case(&["rectangle/rectops"])
            .map(|(index, _)| index)
            .collect();
        assert_eq!(named, [2]);

        let prefix = Where {
            args: Some("case *".into()),
            ..Where::default()
        };
        let comparison = run(1, false);
        let observed = &comparison.observations[0];
        assert_eq!(
            observed
                .entries
                .iter()
                .filter(|entry| prefix.covers(observed, entry))
                .count(),
            7
        );
    }

    #[test]
    fn what_is_refused() {
        let gap = |body: &str| Gaps::parse(&format!("[[gap]]\ncase = \"c\"\n{body}"));
        assert!(
            gap("kind = \"gap\"\nreason = \" \"")
                .unwrap_err()
                .contains("no reason")
        );
        assert!(
            gap("kind = \"divergence\"\nreason = \"On purpose\"")
                .unwrap_err()
                .contains("direction")
        );
        assert!(
            gap("kind = \"gap\"\nagree = \"most\"\nreason = \"r\"")
                .unwrap_err()
                .contains("agreed/total")
        );
        assert!(gap("kind = \"excuse\"\nreason = \"r\"").is_err());
        assert!(
            gap("kind = \"gap\"\nreason = \"r\"\nprobe = \"x\"")
                .unwrap_err()
                .contains("unknown field")
        );
        assert!(
            gap("kind = \"divergence\"\ndirection = \"stricter\"\ncite = \"specs/LANGUAGE.md\"\nreason = \"On purpose\"").is_ok()
        );
        assert_eq!(
            Gaps::parse("# nothing is excused\n").unwrap(),
            Gaps::default()
        );
    }
}
