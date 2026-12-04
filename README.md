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

It records. **PalmLoom, its first consumer, records a real Palm OS ROM
under MAME with it**: the host is a command of PalmLoom's own that
retroracle runs, hands the probe to, and stops at the end marker. What is
PalmLoom's and what is every project's is still to be drawn apart, and
WinLoom is next (`ROADMAP.md`).

| Part | Where | State |
| --- | --- | --- |
| The wire format a probe writes, and its vectors | `wire.rs`, `vectors/wire.json` | Built |
| A recording, with its provenance, as canonical JSON | `recording.rs` | Built |
| Hashes, and a case's hash | `hash.rs` | Built |
| A subject's observations held to a recording's | `compare.rs` | Built: exact comparison only |
| Known differences as data, and the ratchet | `gaps.rs` | Built |
| A project's `oracle.toml`: media, hosts, configurations, cases | `config.rs` | Built |
| Media fetched, supplied, or a tool, each held to its pin | `media.rs` | Built |
| A host run with no window, to its end marker or its budget | `host.rs` | Built |
| Cases found by convention, their sidecars and their hashes | `case.rs` | Built |
| One run, and each way it ends; a recording written only when the reference answers the same twice | `record.rs` | Built, for a host that is a command |
| Recordings stale, missing and orphaned | `record.rs` | Built, by the case's hash; not yet by the reference's identity |
| MAME run | `host.rs` | Its command line only; PalmLoom runs MAME by a script of its own |
| Timelines played | | To come |
| Installations and their fingerprints | | To come |
| The conformance report, and citations | | To come |
| DOSBox, QEMU, FS-UAE; a display that is not there | | To come |
| Tolerances a case declares; reducers | | To come |

## The command

```
retroracle media [--fetch]             what media is to hand
retroracle configurations              which references are ready
retroracle cases                       the cases, and where each is recorded
retroracle build [CASE...]             builds stimuli
retroracle record [CASE...] [--configuration C] [--twice] [--check] [--jobs N]
                                       asks the reference, and writes
retroracle reproduce [CASE...] [--configuration C]
                                       asks again and compares, writing nothing
retroracle status                      recordings stale, missing or orphaned
retroracle records OUTPUT [--latin1]   a probe's output, as records
retroracle compare RECORDING OUTPUT [--gaps FILE] [--latin1]
                                       a subject's output, held
```

The oracle is the directory a project's `oracle.toml` is in: the one
`--oracle` names, or `oracle/`, or here. A command that ran and found
something wanting exits 1; one that could not run exits 2.

### Recording

`examples/stand-in` is a project whose reference is a shell, to try the
recorder with no emulator:

```
$ cd examples/stand-in
$ retroracle record
arithmetic/sums on sh: as recorded
```

A run ends in one of six ways, and only the first writes anything:

| Outcome | Meaning |
| --- | --- |
| complete | The end marker arrived and the output validates |
| silent | The host ran and nothing was written |
| truncated | Records arrived, the host ended, and the end marker did not arrive |
| timeout | No end marker within the budget |
| host-failed | The host itself failed |
| invalid | Something was written that is not the wire format |

The others keep the run's directory, with the host's log, under `build/runs/`.

- A case with no recording is asked **twice**, and recorded only if the two
  answers are the same bytes. A reference that does not agree with itself is
  `unstable`, and nothing is written.
- Recording a case that has a recording says what changed, by record, before
  it writes; `--check` says and does not write.
- `reproduce` asks again and writes nothing: does my reference still agree?
- `--jobs N` makes N runs side by side: each is a reference of its own, in
  a directory of its own.
- The run ends at the end marker, not at a budget of time: a host that never
  exits is stopped when its probe is done.

### Media

In PalmLoom:

```
$ retroracle media --fetch
mame: ready (0.264 (unknown))
rom-iii-30: ready (oracle/.cache/media/rom-iii-30)
rom-iii-30-debug: ready (oracle/.cache/media/rom-iii-30-debug)
```

## A project's oracle.toml

`examples/palmloom/oracle.toml` is PalmLoom's own, and is read by this
repository's tests:

```toml
[project]
name = "palmloom"

[media.rom-iii-30]
source = "fetch"
url = "https://archive.org/download/mame-0.221-roms-merged/pilot1k.zip/palmos30-en.rom"
sha256 = "5de71eef687ef32ed94d2353184e80ccd5b15239739d20b882ee83c441c1f3ef"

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

A host whose driver is `command` is a program of the project's own, handed
the stimulus and where to write the records:

```toml
[cases]
source = "sh"                       # cases/<suite>/<name>.sh is <suite>/<name>

[host.sh]
driver = "command"
command = "sh"
args = ["{stimulus}", "{output}"]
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
