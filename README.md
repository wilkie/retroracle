# retroracle

One oracle for the Looms.

[WinLoom](https://github.com/wilkie/WinLoom), MacLoom, AmiLoom, retrochains
and caturra each hold their own implementation to the real thing: a real
Windows, a real ROM, a real compiler, a real JDK. Each grew its own way of
doing it. retroracle is the one they are to share, so that media is pinned
and fetched, references installed, emulators run, and what they answer
captured, in one form across the projects.

An oracle is a loop of five steps:

1. **Provision** the real system, reproducibly, from pinned media.
2. **Ask** it a question with known inputs.
3. **Record** what it answers, with enough of where it came from to trust
   it and ask again.
4. **Replay** the same question on our own implementation.
5. **Hold** the two to each other, and let the list of excused differences
   only shrink.

`SPEC.md` is the design: what the five projects do today, what is the same
in all of them, and the one form proposed. `ROADMAP.md` is the order it is
to be built in, and who takes it up when.

## Status

A scaffold, with the parts that need no emulator built and tested. **It
does not record yet.** PalmLoom is to be its first consumer, and WinLoom the
second (`ROADMAP.md`).

| Part | Where | State |
| --- | --- | --- |
| The wire format a probe writes, and its vectors | `wire.rs`, `vectors/wire.json` | Built |
| A recording, with its provenance, as canonical JSON | `recording.rs` | Built |
| Hashes, and a case's hash | `hash.rs` | Built |
| A subject's observations held to a recording's | `compare.rs` | Built: exact comparison only |
| Known differences as data, and the ratchet | `gaps.rs` | Built |
| A project's `oracle.toml`: media, hosts, configurations | `config.rs` | Built |
| Media fetched, supplied, or a tool, each held to its pin | `media.rs` | Built |
| A host run with no window, to its end or its budget; MAME | `host.rs` | Built; MAME's command line only, and not yet run by it |
| Cases and their discovery | | To come |
| Installations and their fingerprints | | To come |
| The recorder, joining these up | | To come |
| Stale recordings found | | To come |
| The conformance report, and citations | | To come |
| DOSBox, QEMU, FS-UAE; a display that is not there | | To come |
| Tolerances a case declares; reducers | | To come |

## The command

```
retroracle media [--fetch] [DIRECTORY]       what media is to hand
retroracle configurations [DIRECTORY]        which references are ready
retroracle records OUTPUT [--latin1]         a probe's output, as records
retroracle compare RECORDING OUTPUT [--gaps FILE] [--latin1]
                                             a subject's output, held
```

`DIRECTORY` is where a project's `oracle.toml` is: `oracle/`, or here. A
command that ran and found something wanting exits 1; one that could not run
exits 2.

In PalmLoom, with no ROM supplied:

```
$ retroracle media
mame: ready (0.264 (unknown))
rom-iii-30: missing
rom-iii-30-debug: missing
```

## A project's oracle.toml

`examples/palmloom/oracle.toml` is PalmLoom's own, and is read by this
repository's tests:

```toml
[project]
name = "palmloom"

[paths]
supplied = "roms"

[media.rom-iii-30]
source = "supply"
about = "Palm III, Palm OS 3.0, English: MAME's palmos30-en.rom"
size = 2097152
sha1 = "7fbf592b4dc8c222be510f6cfda21d48ebe22413"

[host.mame]
driver = "mame"
command = "mame"
version = "0.264"

[configuration.iii-30]
label = "Palm III, 2 MB, Palm OS 3.0 (English)"
default = true
media = ["rom-iii-30"]
host = "mame"
options = { driver = "palmiii", bios = "3.0e", ramsize = "2M" }
```

Media is one of three things: `fetch` (a URL, held to a SHA-256), `supply`
(the person's own, told apart by its content and never its name), or `tool`
(a program on the host, held to its version). Nothing of anyone else's is
ever committed.

## In a project's tests

The library is what a project's replay uses, so that no project writes a
comparer of its own:

```rust
use retroracle::{compare::compare, gaps::Gaps, recording::{Observation, Recording}, wire};

let recording = Recording::from_json(&std::fs::read_to_string(path)?)?;
let records = wire::parse(&what_our_engine_wrote, wire::Encoding::Ascii)?;
let subject = [("records".to_string(), Observation::records(&records))].into();

let problems = gaps.judge(&compare(&recording, &subject));
assert!(problems.is_empty(), "{problems:?}");
```

## Development

Rust 1.95 (`rust-toolchain.toml`).

```
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The tests need no emulator, no media and no network.
