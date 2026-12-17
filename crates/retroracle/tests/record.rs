//! The recorder, held to a reference that is only a shell
//! (`examples/stand-in`): every way a run ends, and what is written when.

// `recorder` and `recorded` are the two words this is about.
#![allow(clippy::similar_names)]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use retroracle::case::Case;
use retroracle::record::{Before, Outcome, Recorded, Recorder, Status};

/// A copy of the example, of a test's own.
fn project(name: &str) -> Recorder {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let target = to.join(path.file_name().unwrap());
            if path.is_dir() {
                copy(&path, &target);
            } else {
                fs::copy(&path, &target).unwrap();
            }
        }
    }
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/stand-in");
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&directory);
    copy(&example, &directory);
    let _ = fs::remove_dir_all(directory.join("build"));
    Recorder::open(&directory).unwrap()
}

/// A case of one script, and perhaps a sidecar.
fn case(recorder: &Recorder, id: &str, script: &str, sidecar: Option<&str>) -> Case {
    let path = recorder.directory.join("cases").join(format!("{id}.sh"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, script).unwrap();
    if let Some(sidecar) = sidecar {
        fs::write(path.with_extension("toml"), sidecar).unwrap();
    }
    let cases = recorder.cases().unwrap();
    cases.into_iter().find(|case| case.id == id).unwrap()
}

fn outcome(
    recorder: &Recorder,
    id: &str,
    script: &str,
    sidecar: Option<&str>,
) -> (Outcome, PathBuf) {
    let case = case(recorder, id, script, sidecar);
    let attempt = recorder.attempt(&case, "sh", 1).unwrap();
    (attempt.outcome, attempt.scratch)
}

const ONE: &str = "printf 'f\\ta\\t1\\n' >> \"$1\"\n";
const END: &str = "printf '#end\\t\\tok\\n' >> \"$1\"\n";

#[test]
fn the_example_is_as_it_was_recorded() {
    let recorder = project("example");
    let cases = recorder.cases().unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].id, "arithmetic/sums");

    // Asked again, the reference answers what is committed, and nothing is
    // written.
    let path = recorder.recording_path("arithmetic/sums", "sh");
    let committed = fs::read(&path).unwrap();
    let recorded = recorder.record(&cases[0], "sh", None, true).unwrap();
    let Recorded::Stable {
        before,
        written,
        runs,
        recording,
    } = recorded
    else {
        panic!("{recorded:?}");
    };
    assert_eq!((before, written, runs), (Before::Same, false, 1));
    assert_eq!(recording.to_canonical_json().as_bytes(), committed);
    assert_eq!(
        recorder.status().unwrap().0,
        [("arithmetic/sums".into(), "sh".into(), Status::Recorded)]
    );
}

#[test]
fn every_way_a_run_ends() {
    let recorder = project("outcomes");

    let (complete, scratch) = outcome(&recorder, "ends/complete", &format!("{ONE}{END}"), None);
    assert!(matches!(complete, Outcome::Complete(_)));
    assert!(!scratch.exists(), "a complete run keeps nothing");

    let (silent, scratch) = outcome(&recorder, "ends/silent", "echo started\n", None);
    assert_eq!(silent, Outcome::Silent);
    assert!(
        fs::read_to_string(scratch.join("host.log"))
            .unwrap()
            .contains("started")
    );

    let (truncated, scratch) = outcome(&recorder, "ends/truncated", ONE, None);
    assert_eq!(truncated, Outcome::Truncated { records: 1 });
    assert_eq!(fs::read(scratch.join("records.out")).unwrap(), b"f\ta\t1\n");

    let quick = Some("timeout = 0.4\n");
    let (timeout, _) = outcome(
        &recorder,
        "ends/timeout",
        &format!("{ONE}sleep 60\n"),
        quick,
    );
    assert_eq!(timeout, Outcome::Timeout);

    let (failed, _) = outcome(&recorder, "ends/failed", &format!("{ONE}exit 3\n"), None);
    assert_eq!(failed, Outcome::HostFailed { code: Some(3) });

    let (invalid, _) = outcome(
        &recorder,
        "ends/invalid",
        &format!("echo no tabs >> \"$1\"\n{END}"),
        None,
    );
    assert!(matches!(invalid, Outcome::Invalid(_)), "{invalid:?}");

    // A host that never exits is stopped at the end marker, not at its
    // budget.
    let started = std::time::Instant::now();
    let (waiting, _) = outcome(
        &recorder,
        "ends/waiting",
        &format!("{ONE}{END}sleep 60\n"),
        None,
    );
    assert!(matches!(waiting, Outcome::Complete(_)));
    assert!(started.elapsed().as_secs() < 15);
}

#[test]
fn a_recording_is_written_when_the_reference_agrees_with_itself() {
    let recorder = project("stable");
    let new = case(
        &recorder,
        "new/one",
        &format!("{ONE}{END}"),
        Some("about = \"One record\"\n"),
    );
    let path = recorder.recording_path("new/one", "sh");

    // Asked and not written.
    let checked = recorder.record(&new, "sh", None, false).unwrap();
    assert!(matches!(
        checked,
        Recorded::Stable {
            before: Before::Nothing,
            written: false,
            runs: 2,
            ..
        }
    ));
    assert!(!path.exists());

    // A case with no recording is asked twice.
    let recorded = recorder.record(&new, "sh", None, true).unwrap();
    assert!(matches!(
        recorded,
        Recorded::Stable {
            before: Before::Nothing,
            written: true,
            runs: 2,
            ..
        }
    ));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"case\": \"new/one\"") && text.contains("\"version\": \"posix\""));

    // The case changes: its recording is stale, and recording it again says
    // what changed before it writes.
    let changed = case(
        &recorder,
        "new/one",
        &format!("printf 'f\\ta\\t2\\n' >> \"$1\"\n{END}"),
        None,
    );
    let stale = recorder.status().unwrap().0;
    assert!(stale.contains(&("new/one".into(), "sh".into(), Status::Stale)));
    let again = recorder.record(&changed, "sh", None, true).unwrap();
    let Recorded::Stable {
        before: Before::Changed(changes),
        written: true,
        runs: 1,
        ..
    } = again
    else {
        panic!("{again:?}");
    };
    assert_eq!(
        changes,
        [
            "the case is not the one that was recorded",
            "records: f(a): 1 became 2"
        ]
    );
    assert_ne!(fs::read_to_string(&path).unwrap(), text);

    // The case goes: its recording is orphaned.
    fs::remove_file(&changed.source).unwrap();
    assert_eq!(recorder.status().unwrap().1, [path]);
}

#[test]
fn a_reference_that_does_not_agree_with_itself_is_not_recorded() {
    let recorder = project("unstable");
    // The shell's own process number: not the same twice.
    let script = format!("printf 'pid\\t\\t%s\\n' \"$$\" >> \"$1\"\n{END}");
    let unstable = case(&recorder, "new/pid", &script, None);
    let recorded = recorder.record(&unstable, "sh", None, true).unwrap();
    let Recorded::Unstable { differences } = recorded else {
        panic!("{recorded:?}");
    };
    assert!(
        differences[0].starts_with("records: pid(): "),
        "{differences:?}"
    );
    assert!(!recorder.recording_path("new/pid", "sh").exists());

    // And a run that fails is not recorded either.
    let silent = case(&recorder, "new/silent", "true\n", None);
    let failed = recorder.record(&silent, "sh", None, true).unwrap();
    assert!(matches!(failed, Recorded::Failed(attempt) if attempt.outcome == Outcome::Silent));
}

#[test]
fn what_cannot_be_run_is_refused() {
    let recorder = project("refused");
    let timeline = "[[timeline]]\nwhen = { after = \"1s\" }\ndo = { key = \"a\" }\n";
    let timed = case(
        &recorder,
        "new/timeline",
        &format!("{ONE}{END}"),
        Some(timeline),
    );
    assert!(
        recorder
            .attempt(&timed, "sh", 1)
            .unwrap_err()
            .contains("is given none to play")
    );

    let elsewhere = case(
        &recorder,
        "new/elsewhere",
        END,
        Some("configurations = [\"dos\"]\n"),
    );
    assert!(
        elsewhere
            .configurations(&recorder.project)
            .unwrap_err()
            .contains("dos: not declared")
    );
    assert!(recorder.attempt(&elsewhere, "dos", 1).is_err());
}

#[test]
fn a_program_case_is_its_media_and_what_it_is_handed() {
    let recorder = project("program");
    // The program, and a file of its own, as fetched media already cached;
    // a host that is handed both and the timeline.
    let program = format!("printf 'with\\t\\t%s\\n' \"$(basename \"$2\")\" >> \"$1\"\nprintf 'timeline\\t\\t%s\\n' \"$3\" >> \"$1\"\n{END}");
    let data = "the program's own file\n";
    let cache = recorder.directory.join(".cache/media");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("game"), &program).unwrap();
    fs::write(cache.join("game-data"), data).unwrap();
    let mut toml = fs::read_to_string(recorder.directory.join("oracle.toml")).unwrap();
    for (name, bytes) in [("game", program.as_bytes()), ("game-data", data.as_bytes())] {
        writeln!(
            toml,
            "\n[media.{name}]\nsource = \"fetch\"\nurl = \"https://example.invalid/{name}\"\nsha256 = \"{}\"",
            retroracle::hash::sha256_hex(bytes)
        )
        .unwrap();
    }
    toml.push_str("\n[host.player]\ndriver = \"command\"\ncommand = \"sh\"\nargs = [\"{stimulus}\", \"{output}\", \"{with}\", \"{timeline}\"]\nversion = \"posix\"\ntimeout = 20\n\n[configuration.player]\nlabel = \"A shell handed a program\"\nhost = \"player\"\n");
    fs::write(recorder.directory.join("oracle.toml"), toml).unwrap();
    let recorder = Recorder::open(&recorder.directory).unwrap();
    let sidecar = "program = \"game\"\nwith = [\"game-data\"]\nconfigurations = [\"player\"]\n[[timeline]]\nat = 2\npicture = \"first\"\n";
    let path = recorder.directory.join("cases/games/game.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, sidecar).unwrap();

    let cases = recorder.cases().unwrap();
    let game = cases.iter().find(|case| case.id == "games/game").unwrap();
    assert!(game.is_program());
    assert_eq!(game.stimulus, cache.join("game"));
    recorder.build(game).unwrap();
    let attempt = recorder.attempt(game, "player", 1).unwrap();
    let Outcome::Complete(recording) = attempt.outcome else {
        panic!("{:?}", attempt.outcome);
    };
    let records = recording.observations["records"].value.clone().unwrap();
    let said: Vec<String> = records
        .as_array()
        .unwrap()
        .iter()
        .map(|record| format!("{} {}", record["function"].as_str().unwrap(), record["result"].as_str().unwrap()))
        .collect();
    assert_eq!(
        said,
        ["with game-data", "timeline [{\"at\":2,\"picture\":\"first\"}]"],
        "{records}"
    );
}
