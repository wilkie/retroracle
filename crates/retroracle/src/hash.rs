//! Hashes: SHA-256 for everything retroracle writes, and SHA-1 only to tell
//! apart media that the world already knows by it (MAME's ROM lists).

use sha1::Sha1;
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

/// `sha256:` and the hash in hex: how a recording names a hash.
pub fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex(&Sha256::digest(bytes)))
}

/// The bare SHA-256 in hex, as a manifest pins it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The bare SHA-1 in hex.
pub fn sha1_hex(bytes: &[u8]) -> String {
    hex(&Sha1::digest(bytes))
}

/// A case's hash: over everything that decides what the reference is asked
/// -- a probe's binary and what is bound in with it, an invocation's inputs
/// and arguments, the timeline, the options it overrides (`SPEC.md`, 6.1).
///
/// The parts are named, and hashed in the order of their names, each with
/// its length, so that the hash does not depend on the order they were
/// given in and no two sets of parts run together into the same bytes.
#[derive(Debug, Default)]
pub struct CaseHash {
    parts: Vec<(String, Vec<u8>)>,
}

impl CaseHash {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn part(mut self, name: &str, bytes: &[u8]) -> Self {
        self.parts.push((name.to_string(), bytes.to_vec()));
        self
    }

    pub fn finish(mut self) -> String {
        self.parts.sort();
        let mut hasher = Sha256::new();
        for (name, bytes) in &self.parts {
            hasher.update((name.len() as u64).to_be_bytes());
            hasher.update(name.as_bytes());
            hasher.update((bytes.len() as u64).to_be_bytes());
            hasher.update(bytes);
        }
        format!("sha256:{}", hex(&hasher.finalize()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_answers() {
        assert_eq!(
            sha256(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn a_case_hash_is_of_its_parts_and_not_their_order() {
        let one = CaseHash::new()
            .part("binary", b"code")
            .part("timeline", b"[]")
            .finish();
        let other = CaseHash::new()
            .part("timeline", b"[]")
            .part("binary", b"code")
            .finish();
        assert_eq!(one, other);
        assert_ne!(one, CaseHash::new().part("binary", b"code").finish());
        assert_ne!(
            one,
            CaseHash::new()
                .part("binary", b"cod")
                .part("timeline", b"e[]")
                .finish()
        );
        // The boundary between a name and its bytes is part of the hash.
        assert_ne!(
            CaseHash::new().part("ab", b"c").finish(),
            CaseHash::new().part("a", b"bc").finish()
        );
    }
}
