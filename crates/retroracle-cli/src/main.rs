//! The `retroracle` command.
//!
//! ```text
//! retroracle media [--fetch] [DIRECTORY]       what media is to hand
//! retroracle configurations [DIRECTORY]        which references are ready
//! retroracle records OUTPUT [--latin1]         a probe's output, as records
//! retroracle compare RECORDING OUTPUT [--gaps FILE] [--latin1]
//!                                              a subject's output, held
//! ```
//!
//! `DIRECTORY` is where a project's `oracle.toml` is: `oracle`, or here.
//! Recording itself is not built yet (`ROADMAP.md`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use retroracle::compare::compare;
use retroracle::config::Project;
use retroracle::gaps::Gaps;
use retroracle::media::State;
use retroracle::recording::{Observation, Recording};
use retroracle::wire::{self, Encoding};

const USAGE: &str = "\
retroracle media [--fetch] [DIRECTORY]
retroracle configurations [DIRECTORY]
retroracle records OUTPUT [--latin1]
retroracle compare RECORDING OUTPUT [--gaps FILE] [--latin1]
retroracle version";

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
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
    };
    let gaps_file = value("--gaps");
    let plain: Vec<&String> = args
        .iter()
        .skip(1)
        .filter(|arg| !arg.starts_with("--") && Some(*arg) != gaps_file)
        .collect();
    let encoding = if flag("--latin1") {
        Encoding::Latin1
    } else {
        Encoding::Ascii
    };

    match args.first().map(String::as_str) {
        Some("media") => media(&directory(plain.first().copied())?, flag("--fetch")),
        Some("configurations") => configurations(&directory(plain.first().copied())?),
        Some("records") => {
            let [output] = plain[..] else {
                return Err(USAGE.into());
            };
            let records =
                wire::parse(&read(output)?, encoding).map_err(|e| format!("{output}: {e}"))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&records).map_err(|e| e.to_string())?
            );
            Ok(true)
        }
        Some("compare") => {
            let [recording, output] = plain[..] else {
                return Err(USAGE.into());
            };
            held(recording, output, gaps_file.map(String::as_str), encoding)
        }
        Some("version") => {
            println!("retroracle {}", retroracle::VERSION);
            Ok(true)
        }
        _ => Err(USAGE.into()),
    }
}

/// Where the `oracle.toml` is: where it is said to be, or `oracle`, or here.
fn directory(given: Option<&String>) -> Result<PathBuf, String> {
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

/// Says what each piece of media is: to hand, missing, or not what is
/// pinned; and fetches what is fetched, where asked.
fn media(directory: &Path, fetch: bool) -> Result<bool, String> {
    let project = Project::load(directory)?;
    let cache = directory.join(&project.paths.cache);
    let supplied = directory.join(&project.paths.supplied);
    let mut ready = true;

    for (name, media) in &project.media {
        let mut state = media.check(name, &cache, &supplied);
        if fetch
            && state == State::Missing
            && matches!(media, retroracle::media::Media::Fetch { .. })
        {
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
                !matches!(
                    project.media[*media].check(media, &cache, &supplied),
                    State::Ready { .. }
                )
            })
            .cloned()
            .collect();
        let host = &project.host[&configuration.host];
        if retroracle::media::tool_version(&host.command, &["-version".to_string()]).is_none()
            && retroracle::media::tool_version(&host.command, &["--version".to_string()]).is_none()
        {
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
            println!(
                "{name}{mark}: needs {}: {}",
                wanting.join(", "),
                configuration.label
            );
        }
    }
    Ok(any)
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
        println!(
            "{}: {} of {} agree",
            observed.name,
            observed.agreed(),
            observed.entries.len()
        );
    }
    for problem in &problems {
        println!("{problem}");
    }
    println!(
        "{} on {}: {}",
        comparison.case,
        comparison.configuration,
        if problems.is_empty() {
            "held"
        } else {
            "not held"
        }
    );
    Ok(problems.is_empty())
}
