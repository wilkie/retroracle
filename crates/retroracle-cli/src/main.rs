//! The `retroracle` command.
//!
//! The oracle is the directory a project's `oracle.toml` is in: the one
//! `--oracle` names, or `oracle/`, or here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use retroracle::case;
use retroracle::compare::compare;
use retroracle::config::Project;
use retroracle::gaps::Gaps;
use retroracle::media::{self, Media, State};
use retroracle::record::{Before, Recorded, Recorder, Status};
use retroracle::recording::{Observation, Recording};
use retroracle::wire::{self, Encoding};

const USAGE: &str = "\
retroracle media [--fetch]             what media is to hand
retroracle configurations              which references are ready
retroracle cases                       the cases, and where each is recorded
retroracle build [CASE...]             builds stimuli
retroracle record [CASE...] [--configuration C] [--twice] [--check]
                                       asks the reference, and writes
retroracle reproduce [CASE...] [--configuration C]
                                       asks again and compares, writing nothing
retroracle status                      recordings stale, missing or orphaned
retroracle records OUTPUT [--latin1]   a probe's output, as records
retroracle compare RECORDING OUTPUT [--gaps FILE] [--latin1]
                                       a subject's output, held
retroracle version

  --oracle DIRECTORY    where oracle.toml is: oracle/, or here
  CASE                  a case's id, or a suite's, ending in /";

/// The flags that take a value.
const VALUED: [&str; 3] = ["--oracle", "--gaps", "--configuration"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("retroracle: {message}");
            ExitCode::from(2)
        }
    }
}

/// Runs a command. `Ok(false)` is a command that ran and found something
/// wanting; an error is one that could not run.
fn run(args: &[String]) -> Result<bool, String> {
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };
    let mut plain = Vec::new();
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        if VALUED.contains(&arg.as_str()) {
            rest.next().ok_or_else(|| format!("{arg} needs a value"))?;
        } else if !arg.starts_with("--") {
            plain.push(arg.as_str());
        }
    }
    let encoding = if flag("--latin1") {
        Encoding::Latin1
    } else {
        Encoding::Ascii
    };
    let oracle = || directory(value("--oracle"));

    match args.first().map(String::as_str) {
        Some("media") => media(&oracle()?, flag("--fetch")),
        Some("configurations") => configurations(&oracle()?),
        Some("cases") => cases(&Recorder::open(&oracle()?)?),
        Some("build") => build(&Recorder::open(&oracle()?)?, &plain),
        Some("record") => {
            let runs = flag("--twice").then_some(2);
            let recorder = Recorder::open(&oracle()?)?;
            record(
                &recorder,
                &plain,
                value("--configuration"),
                runs,
                !flag("--check"),
            )
        }
        Some("reproduce") => {
            let recorder = Recorder::open(&oracle()?)?;
            record(&recorder, &plain, value("--configuration"), Some(1), false)
        }
        Some("status") => status(&Recorder::open(&oracle()?)?),
        Some("records") => {
            let [output] = plain[..] else {
                return Err(USAGE.into());
            };
            let records =
                wire::parse(&read(output)?, encoding).map_err(|e| format!("{output}: {e}"))?;
            let json = serde_json::to_string_pretty(&records).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(true)
        }
        Some("compare") => {
            let [recording, output] = plain[..] else {
                return Err(USAGE.into());
            };
            held(recording, output, value("--gaps"), encoding)
        }
        Some("version") => {
            println!("retroracle {}", retroracle::VERSION);
            Ok(true)
        }
        _ => Err(USAGE.into()),
    }
}

/// Where the `oracle.toml` is: where it is said to be, or `oracle`, or here.
fn directory(given: Option<&str>) -> Result<PathBuf, String> {
    let candidates = match given {
        Some(given) => vec![PathBuf::from(given)],
        None => vec![PathBuf::from("oracle"), PathBuf::from(".")],
    };
    candidates
        .into_iter()
        .find(|directory| directory.join("oracle.toml").is_file())
        .ok_or_else(|| "no oracle.toml here or in oracle/".to_string())
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// A path as a person in this directory would write it.
fn near(path: &Path) -> String {
    let here = std::env::current_dir().ok();
    here.and_then(|here| path.strip_prefix(here).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Says what each piece of media is: to hand, missing, or not what is
/// pinned; and fetches what is fetched, where asked.
fn media(directory: &Path, fetch: bool) -> Result<bool, String> {
    let project = Project::load(directory)?;
    let cache = directory.join(&project.paths.cache);
    let supplied = directory.join(&project.paths.supplied);
    let mut ready = true;

    for (name, media) in &project.media {
        let mut state = media.check(name, &cache, &supplied);
        if fetch && state == State::Missing && matches!(media, Media::Fetch { .. }) {
            media.fetch(name, &cache)?;
            state = media.check(name, &cache, &supplied);
        }
        match state {
            State::Ready {
                version: Some(version),
                ..
            } => println!("{name}: ready ({version})"),
            State::Ready { path, .. } => println!("{name}: ready ({})", path.display()),
            State::Missing => {
                ready = false;
                println!("{name}: missing");
            }
            State::Wrong { path, found } => {
                ready = false;
                println!("{name}: {} is {found}, not what is pinned", path.display());
            }
        }
    }
    Ok(ready)
}

/// Says which configurations have all their media, and their host.
fn configurations(directory: &Path) -> Result<bool, String> {
    let project = Project::load(directory)?;
    let cache = directory.join(&project.paths.cache);
    let supplied = directory.join(&project.paths.supplied);
    let default = project.default_configuration();
    let mut any = false;

    for name in project.configuration.keys() {
        let configuration = project.resolve(name)?;
        let mut wanting: Vec<String> = configuration
            .media
            .iter()
            .filter(|media| {
                let state = project.media[*media].check(media, &cache, &supplied);
                !matches!(state, State::Ready { .. })
            })
            .cloned()
            .collect();
        let host = &project.host[&configuration.host];
        let runs = match &host.version_args {
            Some(args) => media::tool_version(&host.command, args).is_some(),
            None => ["-version", "--version"]
                .iter()
                .any(|arg| media::tool_version(&host.command, &[(*arg).to_string()]).is_some()),
        };
        if !runs {
            wanting.push(format!("the host, {}", host.command));
        }
        let mark = if default == Some(name.as_str()) {
            " (default)"
        } else {
            ""
        };
        if wanting.is_empty() {
            any = true;
            println!("{name}{mark}: ready: {}", configuration.label);
        } else {
            let wanting = wanting.join(", ");
            println!("{name}{mark}: needs {wanting}: {}", configuration.label);
        }
    }
    Ok(any)
}

/// Lists the cases, each with the configurations it is recorded on.
fn cases(recorder: &Recorder) -> Result<bool, String> {
    for case in recorder.cases()? {
        let on = case.configurations(&recorder.project)?.join(", ");
        match &case.sidecar.about {
            Some(about) => println!("{}: {on}: {about}", case.id),
            None => println!("{}: {on}", case.id),
        }
    }
    Ok(true)
}

fn build(recorder: &Recorder, named: &[&str]) -> Result<bool, String> {
    let cases = recorder.cases()?;
    let mut built = true;
    for case in case::select(&cases, named)? {
        match recorder.build(case) {
            Ok(()) => println!("{}: built: {}", case.id, near(&case.stimulus)),
            Err(error) => {
                built = false;
                println!("{error}");
            }
        }
    }
    Ok(built)
}

/// Records, or with `write` unset only asks and compares.
fn record(
    recorder: &Recorder,
    named: &[&str],
    configuration: Option<&str>,
    runs: Option<usize>,
    write: bool,
) -> Result<bool, String> {
    let cases = recorder.cases()?;
    let mut good = true;

    for case in case::select(&cases, named)? {
        let on = match configuration {
            Some(configuration) => vec![configuration.to_string()],
            None => case.configurations(&recorder.project)?,
        };
        for configuration in on {
            let what = format!("{} on {configuration}", case.id);
            match recorder.record(case, &configuration, runs, write)? {
                Recorded::Stable {
                    runs,
                    before,
                    written,
                    recording,
                } => {
                    let records = recording.observations["records"]
                        .as_records()
                        .map_or(0, |records| records.len());
                    match before {
                        Before::Same => println!("{what}: as recorded"),
                        Before::Nothing if written => {
                            println!(
                                "{what}: recorded: {records} records, the same in {runs} runs"
                            );
                        }
                        Before::Nothing => {
                            good = false;
                            println!("{what}: not recorded yet: {records} records");
                        }
                        Before::Changed(changed) => {
                            // Without writing, a change is what was asked
                            // after, and it fails.
                            good &= written;
                            let verb = if written { "recorded again" } else { "differs" };
                            println!("{what}: {verb}:");
                            for change in changed {
                                println!("  {change}");
                            }
                        }
                    }
                }
                Recorded::Unstable { differences } => {
                    good = false;
                    println!("{what}: unstable: the reference did not answer the same twice:");
                    for difference in differences {
                        println!("  {difference}");
                    }
                }
                Recorded::Failed(attempt) => {
                    good = false;
                    println!("{what}: {}", attempt.outcome);
                    println!("  kept: {}", near(&attempt.scratch));
                    for line in attempt
                        .log_tail
                        .lines()
                        .rev()
                        .take(8)
                        .collect::<Vec<_>>()
                        .iter()
                        .rev()
                    {
                        println!("  | {line}");
                    }
                }
            }
        }
    }
    Ok(good)
}

fn status(recorder: &Recorder) -> Result<bool, String> {
    let (statuses, orphans) = recorder.status()?;
    let mut good = orphans.is_empty();
    for (case, configuration, status) in statuses {
        let said = match status {
            Status::Recorded => "recorded",
            Status::Missing => "missing: no recording",
            Status::Stale => "stale: the case is no longer the one recorded",
            Status::Unbuilt => "unbuilt: its stimulus is not built, so it cannot be told",
        };
        good &= status == Status::Recorded;
        println!("{case} on {configuration}: {said}");
    }
    for orphan in orphans {
        println!("{}: orphaned: a recording of no case", near(&orphan));
    }
    Ok(good)
}

/// Holds a subject's output to a recording, with the gaps applied.
fn held(
    recording: &str,
    output: &str,
    gaps: Option<&str>,
    encoding: Encoding,
) -> Result<bool, String> {
    let text = String::from_utf8(read(recording)?).map_err(|e| format!("{recording}: {e}"))?;
    let recording = Recording::from_json(&text).map_err(|e| format!("{recording}: {e}"))?;
    let records = wire::parse(&read(output)?, encoding).map_err(|e| format!("{output}: {e}"))?;
    let gaps = match gaps {
        Some(path) => {
            let text = String::from_utf8(read(path)?).map_err(|e| format!("{path}: {e}"))?;
            Gaps::parse(&text).map_err(|e| format!("{path}: {e}"))?
        }
        None => Gaps::default(),
    };

    let subject = BTreeMap::from([("records".to_string(), Observation::records(&records))]);
    let comparison = compare(&recording, &subject);
    let problems = gaps.judge(&comparison);

    for observed in &comparison.observations {
        let (agreed, of) = (observed.agreed(), observed.entries.len());
        println!("{}: {agreed} of {of} agree", observed.name);
    }
    for problem in &problems {
        println!("{problem}");
    }
    let verdict = if problems.is_empty() {
        "held"
    } else {
        "not held"
    };
    println!(
        "{} on {}: {verdict}",
        comparison.case, comparison.configuration
    );
    Ok(problems.is_empty())
}
