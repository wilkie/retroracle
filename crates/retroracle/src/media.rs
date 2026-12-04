//! Media: the pinned inputs a reference is built from (`SPEC.md`, 5.1).
//!
//! Three ways media arrives. It is **fetched** from where it is published
//! and held to a SHA-256; it is **supplied** by the person, and told apart by
//! its content, never its name; or it is a **tool**, a pinned program on the
//! host. Nothing of anyone else's is ever committed: fetched media lives in
//! the cache, and supplied media where the person put it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::hash;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "source", rename_all = "lowercase", deny_unknown_fields)]
pub enum Media {
    Fetch {
        url: String,
        sha256: String,
    },
    Supply {
        /// For people: what to supply, and from where.
        about: Option<String>,
        size: Option<u64>,
        sha256: Option<String>,
        /// For media the world already knows by its SHA-1.
        sha1: Option<String>,
    },
    Tool {
        command: String,
        /// The arguments that make it say its version.
        #[serde(default = "version_flag")]
        version_args: Vec<String>,
        /// What its version must contain.
        version: Option<String>,
    },
}

fn version_flag() -> Vec<String> {
    vec!["--version".to_string()]
}

/// Whether a piece of media is to hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// There, and what it should be. A tool's `sha256` is empty: its version
    /// is its identity.
    Ready {
        path: PathBuf,
        sha256: String,
        version: Option<String>,
    },
    Missing,
    /// There, and not what it should be.
    Wrong {
        path: PathBuf,
        found: String,
    },
}

/// Where a fetched piece of media is kept.
pub fn cached(cache: &Path, name: &str) -> PathBuf {
    cache.join("media").join(name)
}

impl Media {
    /// Looks for the media, changing nothing.
    pub fn check(&self, name: &str, cache: &Path, supplied: &Path) -> State {
        match self {
            Self::Fetch { sha256, .. } => {
                let path = cached(cache, name);
                match fs::read(&path) {
                    Ok(bytes) if hash::sha256_hex(&bytes) == *sha256 => State::Ready {
                        path,
                        sha256: hash::sha256(&bytes),
                        version: None,
                    },
                    Ok(bytes) => State::Wrong {
                        path,
                        found: hash::sha256_hex(&bytes),
                    },
                    Err(_) => State::Missing,
                }
            }
            Self::Supply { .. } => {
                self.find_supplied(supplied)
                    .map_or(State::Missing, |(path, sha256)| State::Ready {
                        path,
                        sha256,
                        version: None,
                    })
            }
            Self::Tool {
                command,
                version_args,
                version,
            } => {
                let Some(found) = tool_version(command, version_args) else {
                    return State::Missing;
                };
                let path = PathBuf::from(command);
                match version {
                    Some(wanted) if !found.contains(wanted.as_str()) => {
                        State::Wrong { path, found }
                    }
                    _ => State::Ready {
                        path,
                        sha256: String::new(),
                        version: Some(found),
                    },
                }
            }
        }
    }

    /// The file of a directory that is this supplied media, by its content:
    /// its path, and its `sha256:` hash for the recordings.
    pub fn find_supplied(&self, directory: &Path) -> Option<(PathBuf, String)> {
        let Self::Supply {
            size, sha256, sha1, ..
        } = self
        else {
            return None;
        };
        let mut paths: Vec<PathBuf> = fs::read_dir(directory)
            .ok()?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .collect();
        paths.sort();
        for path in paths {
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            if !metadata.is_file() || size.is_some_and(|size| size != metadata.len()) {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            let is = match (sha256, sha1) {
                (Some(sha256), _) => hash::sha256_hex(&bytes) == *sha256,
                (None, Some(sha1)) => hash::sha1_hex(&bytes) == *sha1,
                // Nothing to tell it by: no file is it.
                (None, None) => false,
            };
            if is {
                return Some((path, hash::sha256(&bytes)));
            }
        }
        None
    }

    /// Fetches the media into the cache, with `curl`, and holds it to its
    /// hash. What does not match is not kept: "the source changed; nothing
    /// built from it would be the reference the repository describes."
    pub fn fetch(&self, name: &str, cache: &Path) -> Result<PathBuf, String> {
        let Self::Fetch { url, sha256 } = self else {
            return Err(format!("{name}: not media that is fetched"));
        };
        let path = cached(cache, name);
        if let Ok(bytes) = fs::read(&path)
            && hash::sha256_hex(&bytes) == *sha256
        {
            return Ok(path);
        }
        let directory = path.parent().expect("the cache has a media directory");
        fs::create_dir_all(directory).map_err(|e| format!("{}: {e}", directory.display()))?;
        let partial = path.with_extension("partial");
        let status = Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--retry",
                "3",
                "--output",
            ])
            .arg(&partial)
            .arg(url)
            .status()
            .map_err(|e| format!("curl: {e}"))?;
        if !status.success() {
            let _ = fs::remove_file(&partial);
            return Err(format!("{name}: curl could not fetch {url} ({status})"));
        }
        let found = hash::sha256_hex(&fs::read(&partial).map_err(|e| e.to_string())?);
        if found != *sha256 {
            let _ = fs::remove_file(&partial);
            return Err(format!(
                "{name}: {url} is {found}, not the {sha256} that is pinned"
            ));
        }
        fs::rename(&partial, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

/// What a tool says its version is: the first line it prints that has any
/// text. `None` where it cannot be run.
pub fn tool_version(command: &str, args: &[String]) -> Option<String> {
    // No display: an emulator asked its version may wait on one that is
    // named and does not answer, a minute or more.
    let output = Command::new(command)
        .args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .ok()?;
    let text = [output.stdout, output.stderr].concat();
    String::from_utf8_lossy(&text)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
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

    #[test]
    fn supplied_media_is_told_by_its_content() {
        let directory = scratch("supplied");
        fs::write(directory.join("my dump.bin"), b"a ROM").unwrap();
        fs::write(directory.join("another.bin"), b"A ROM").unwrap();
        fs::create_dir(directory.join("folder")).unwrap();

        let by_sha1 = Media::Supply {
            about: None,
            size: Some(5),
            sha256: None,
            sha1: Some(hash::sha1_hex(b"a ROM")),
        };
        let (path, sha256) = by_sha1.find_supplied(&directory).unwrap();
        assert_eq!(path.file_name().unwrap(), "my dump.bin");
        assert_eq!(sha256, hash::sha256(b"a ROM"));
        assert!(matches!(
            by_sha1.check("rom", &directory, &directory),
            State::Ready { .. }
        ));

        let wrong_size = Media::Supply {
            about: None,
            size: Some(6),
            sha256: None,
            sha1: Some(hash::sha1_hex(b"a ROM")),
        };
        assert_eq!(
            wrong_size.check("rom", &directory, &directory),
            State::Missing
        );
        let by_nothing = Media::Supply {
            about: None,
            size: Some(5),
            sha256: None,
            sha1: None,
        };
        assert_eq!(by_nothing.find_supplied(&directory), None);
        assert_eq!(by_sha1.find_supplied(&directory.join("not there")), None);
    }

    #[test]
    fn fetched_media_is_held_to_its_hash() {
        let cache = scratch("cache");
        let media = Media::Fetch {
            url: "https://example.invalid/disk.img".into(),
            sha256: hash::sha256_hex(b"a disk"),
        };
        assert_eq!(media.check("disk", &cache, &cache), State::Missing);

        fs::create_dir_all(cache.join("media")).unwrap();
        fs::write(cached(&cache, "disk"), b"another disk").unwrap();
        assert!(
            matches!(media.check("disk", &cache, &cache), State::Wrong { found, .. } if found == hash::sha256_hex(b"another disk"))
        );

        fs::write(cached(&cache, "disk"), b"a disk").unwrap();
        assert!(
            matches!(media.check("disk", &cache, &cache), State::Ready { sha256, .. } if sha256 == hash::sha256(b"a disk"))
        );
        // What is there and right is not fetched again: this URL goes nowhere.
        assert_eq!(media.fetch("disk", &cache).unwrap(), cached(&cache, "disk"));
    }

    #[test]
    fn a_tool_is_its_version() {
        let cargo = |version: Option<&str>| Media::Tool {
            command: "cargo".into(),
            version_args: version_flag(),
            version: version.map(str::to_string),
        };
        let none = Path::new("");
        assert!(
            matches!(cargo(None).check("cargo", none, none), State::Ready { version: Some(v), .. } if v.starts_with("cargo "))
        );
        assert!(matches!(
            cargo(Some("cargo ")).check("cargo", none, none),
            State::Ready { .. }
        ));
        assert!(matches!(
            cargo(Some("0.0.0-never")).check("cargo", none, none),
            State::Wrong { .. }
        ));

        let absent = Media::Tool {
            command: "no-such-tool-as-this".into(),
            version_args: version_flag(),
            version: None,
        };
        assert_eq!(absent.check("tool", none, none), State::Missing);
    }

    #[test]
    fn as_it_is_written() {
        let media: std::collections::BTreeMap<String, Media> = toml::from_str(
            r#"
            [disk]
            source = "fetch"
            url = "https://example.invalid/disk.img"
            sha256 = "00"

            [rom]
            source = "supply"
            sha1 = "7fbf592b4dc8c222be510f6cfda21d48ebe22413"
            size = 2097152

            [mame]
            source = "tool"
            command = "mame"
            version_args = ["-version"]
            version = "0.264"
            "#,
        )
        .unwrap();
        assert!(matches!(
            &media["rom"],
            Media::Supply {
                size: Some(2_097_152),
                ..
            }
        ));
        assert!(
            matches!(&media["mame"], Media::Tool { version_args, .. } if version_args == &["-version"])
        );
        assert!(toml::from_str::<Media>("source = \"borrow\"").is_err());
    }
}
