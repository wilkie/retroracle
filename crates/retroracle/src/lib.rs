//! retroracle: one oracle for the Looms.
//!
//! An oracle is a loop of five steps: **provision** the real system from
//! pinned media, **ask** it a question with known inputs, **record** what it
//! answers, **replay** the question on our own implementation, and **hold**
//! the two to each other, letting the list of excused differences only
//! shrink. Each project grew its own; this is the one they share
//! (`SPEC.md`).
//!
//! What is here so far:
//!
//! - [`wire`]: the format a probe writes its records in, and its vectors;
//! - [`recording`]: a recording, with where it came from, as canonical JSON;
//! - [`hash`]: hashes, and a case's hash;
//! - [`compare`]: a subject's observations held to a recording's;
//! - [`gaps`]: known differences as data, and the ratchet;
//! - [`config`]: a project's `oracle.toml`;
//! - [`media`]: media fetched, supplied, or a tool, each held to its pin;
//! - [`host`]: a host run with no window, to its end or its budget;
//! - [`case`]: cases, found by convention, and their hashes;
//! - [`record`]: one run of a case on a configuration, and its recording.
//!
//! What is not: installations and their fingerprints, timelines played,
//! MAME and the other emulators run, the report (`ROADMAP.md`).

pub mod case;
pub mod compare;
pub mod config;
pub mod gaps;
pub mod hash;
pub mod host;
pub mod media;
pub mod record;
pub mod recording;
pub mod wire;

/// The recorder's version, as recordings give it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
