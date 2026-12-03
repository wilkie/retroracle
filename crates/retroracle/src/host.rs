//! Hosts: running an emulator or a runtime with no window and no operator,
//! and knowing when it is done (`SPEC.md`, 5.2 and 9.2).
//!
//! This is the part every project wrote again: a display that is not there,
//! a budget of time, the end of the log when it goes wrong, and killing the
//! whole group, since a host is never asked to quit.

use std::fs::{self, File};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// One run of a host.
#[derive(Debug, Clone)]
pub struct Run {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Variables of ours the host must not see: `DISPLAY`, for one.
    pub env_remove: Vec<String>,
    pub directory: Option<PathBuf>,
    /// A file whose appearing says the run is complete, where the host does
    /// not exit of itself.
    pub done: Option<PathBuf>,
    /// A file the records are written to: its end marker says the run is
    /// complete, as `done` does.
    pub records: Option<PathBuf>,
    pub timeout: Duration,
    /// Where the host's own output goes.
    pub log: PathBuf,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The host exited of itself, with this code; `None` where a signal
    /// ended it.
    Exited(Option<i32>),
    /// The `done` file or the end marker appeared, and the host was stopped.
    Signalled,
    /// Neither, within the budget: the host was stopped.
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub ended: Ended,
    /// The end of the host's log: what to read when a run went wrong.
    pub log_tail: String,
}

const POLL: Duration = Duration::from_millis(50);
const TAIL: usize = 4000;

impl Run {
    pub fn new(program: &str, log: &Path) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            env_remove: Vec::new(),
            directory: None,
            done: None,
            records: None,
            timeout: Duration::from_mins(5),
            log: log.into(),
        }
    }

    /// Runs the host to its end, to its `done` file, or to its budget.
    pub fn run(&self) -> io::Result<Outcome> {
        if let Some(done) = &self.done {
            let _ = fs::remove_file(done);
        }
        let log = File::create(&self.log)?;
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        // A group of its own, so that what the host starts stops with it.
        command.process_group(0);
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        for name in &self.env_remove {
            command.env_remove(name);
        }
        if let Some(directory) = &self.directory {
            command.current_dir(directory);
        }

        let mut child = command.spawn()?;
        let started = Instant::now();
        let ended = loop {
            if let Some(status) = child.try_wait()? {
                break Ended::Exited(status.code());
            }
            let ended = self.records.as_ref().is_some_and(|records| {
                fs::read(records).is_ok_and(|bytes| crate::wire::ended(&bytes))
            });
            if ended || self.done.as_ref().is_some_and(|done| done.exists()) {
                break Ended::Signalled;
            }
            if started.elapsed() >= self.timeout {
                break Ended::TimedOut;
            }
            std::thread::sleep(POLL);
        };
        if !matches!(ended, Ended::Exited(_)) {
            stop(child.id());
            child.wait()?;
        }

        let log = fs::read(&self.log).unwrap_or_default();
        let tail = String::from_utf8_lossy(&log[log.len().saturating_sub(TAIL)..]).into_owned();
        Ok(Outcome {
            ended,
            log_tail: tail,
        })
    }
}

/// Stops a host's whole group: asked, and then not asked.
fn stop(group: u32) {
    let signal = |name: &str| {
        let _ = Command::new("kill")
            .args([name, "--", &format!("-{group}")])
            .stderr(Stdio::null())
            .status();
    };
    signal("-TERM");
    std::thread::sleep(Duration::from_millis(200));
    signal("-KILL");
}

/// What a MAME run needs said.
#[derive(Debug, Clone, Default)]
pub struct Mame {
    pub command: String,
    pub driver: String,
    pub bios: Option<String>,
    pub ramsize: Option<String>,
    pub rompath: PathBuf,
    /// A Lua script run as the machine starts: the recorder's part.
    pub autoboot_script: Option<PathBuf>,
    /// Emulated seconds after which MAME stops of itself.
    pub seconds_to_run: Option<u32>,
    /// A directory of this run's own for MAME's configuration and NVRAM, so
    /// that no run finds what another left.
    pub state: PathBuf,
    /// What the driver takes besides: `-flop1 disk.img`.
    pub extra: Vec<String>,
}

impl Mame {
    /// The run: no window, no sound, no throttle, nothing read from or kept
    /// in the person's own MAME settings. As MacLoom's recorder runs it.
    pub fn run(&self, log: &Path) -> Run {
        let mut run = Run::new(&self.command, log);
        let path = |path: &Path| path.to_string_lossy().into_owned();
        run.args.push(self.driver.clone());
        if let Some(bios) = &self.bios {
            run.args.extend(["-bios".into(), bios.clone()]);
        }
        if let Some(ramsize) = &self.ramsize {
            run.args.extend(["-ramsize".into(), ramsize.clone()]);
        }
        run.args.extend(["-rompath".into(), path(&self.rompath)]);
        run.args.extend(
            [
                "-video",
                "none",
                "-sound",
                "none",
                "-nothrottle",
                "-skip_gameinfo",
            ]
            .map(String::from),
        );
        run.args
            .extend(["-noreadconfig", "-nonvram_save"].map(String::from));
        run.args
            .extend(["-cfg_directory".into(), path(&self.state.join("cfg"))]);
        run.args
            .extend(["-nvram_directory".into(), path(&self.state.join("nvram"))]);
        if let Some(seconds) = self.seconds_to_run {
            run.args
                .extend(["-seconds_to_run".into(), seconds.to_string()]);
        }
        if let Some(script) = &self.autoboot_script {
            run.args.extend(["-autoboot_script".into(), path(script)]);
        }
        run.args.extend(self.extra.iter().cloned());
        // MAME hangs under some displays it is given; with none it does not.
        run.env.push(("SDL_VIDEODRIVER".into(), "dummy".into()));
        run.env.push(("SDL_AUDIODRIVER".into(), "dummy".into()));
        run.env_remove.push("DISPLAY".into());
        run.env_remove.push("WAYLAND_DISPLAY".into());
        run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-scratch")
            .join(name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn shell(directory: &Path, script: &str) -> Run {
        let mut run = Run::new("sh", &directory.join("host.log"));
        run.args = vec!["-c".into(), script.into()];
        run.directory = Some(directory.into());
        run
    }

    #[test]
    fn a_host_that_exits() {
        let directory = scratch("exits");
        let outcome = shell(&directory, "echo started; echo failed >&2; exit 3")
            .run()
            .unwrap();
        assert_eq!(outcome.ended, Ended::Exited(Some(3)));
        assert!(outcome.log_tail.contains("started") && outcome.log_tail.contains("failed"));
    }

    #[test]
    fn a_host_that_says_it_is_done_and_does_not_exit() {
        let directory = scratch("signals");
        let mut run = shell(&directory, "echo records > out; touch done; sleep 60");
        run.done = Some(directory.join("done"));
        // A `done` file a run before left is not this run's.
        fs::write(directory.join("done"), b"").unwrap();
        fs::write(directory.join("out"), b"").unwrap();

        let started = Instant::now();
        assert_eq!(run.run().unwrap().ended, Ended::Signalled);
        assert!(started.elapsed() < Duration::from_secs(30));
        assert_eq!(fs::read(directory.join("out")).unwrap(), b"records\n");
    }

    #[test]
    fn a_host_that_never_ends_and_what_it_started() {
        let directory = scratch("times-out");
        // The host starts another, which would write after the budget.
        let mut run = shell(&directory, "(sleep 2; touch late) & sleep 60");
        run.timeout = Duration::from_millis(300);
        assert_eq!(run.run().unwrap().ended, Ended::TimedOut);
        std::thread::sleep(Duration::from_millis(2500));
        assert!(
            !directory.join("late").exists(),
            "what the host started was stopped with it"
        );
    }

    #[test]
    fn a_host_that_is_not_there() {
        let directory = scratch("absent");
        assert!(
            Run::new("no-such-host-as-this", &directory.join("host.log"))
                .run()
                .is_err()
        );
    }

    #[test]
    fn mame_with_no_window() {
        let mame = Mame {
            command: "mame".into(),
            driver: "palmiii".into(),
            bios: Some("3.0e".into()),
            ramsize: Some("2M".into()),
            rompath: "build/roms".into(),
            autoboot_script: Some("record.lua".into()),
            seconds_to_run: Some(120),
            state: "build/run".into(),
            extra: Vec::new(),
        };
        let run = mame.run(Path::new("build/run/mame.log"));
        let line = run.args.join(" ");
        assert!(line.starts_with(
            "palmiii -bios 3.0e -ramsize 2M -rompath build/roms -video none -sound none -nothrottle"
        ));
        assert!(line.contains("-noreadconfig") && line.contains("-nonvram_save"));
        assert!(line.contains("-cfg_directory build/run/cfg -nvram_directory build/run/nvram"));
        assert!(line.ends_with("-seconds_to_run 120 -autoboot_script record.lua"));
        assert!(
            run.env
                .contains(&("SDL_VIDEODRIVER".into(), "dummy".into()))
        );
        assert!(run.env_remove.contains(&"DISPLAY".to_string()));
    }
}
