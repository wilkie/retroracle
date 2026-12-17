# retroracle: the specification

Status: draft 1, 2026-12-02. Nothing here is implemented.

This document specifies one oracle process for the projects that each grew
their own: WinLoom, MacLoom, AmiLoom, retrochains and caturra. Those five are
the design's priorities. petz.js, nes3.1 and machinery were also read, and are
used as a check that the model stretches, not as requirements.

"The kit" below means retroracle, the shared tooling this spec describes.
What of it is built so far is in `README.md`; the order of the rest is in
`ROADMAP.md`.

The TOML and JSON examples show the proposed shapes. Their values (case names,
option names, counts, hashes) are illustrative, and are not all taken from the
projects.

Contents:

1. [What an oracle is](#1-what-an-oracle-is)
2. [What the five projects do today](#2-what-the-five-projects-do-today)
3. [Principles](#3-principles)
4. [Vocabulary](#4-vocabulary)
5. [The reference: media, hosts, installations, configurations](#5-the-reference)
6. [Cases](#6-cases)
7. [Observations](#7-observations)
8. [Recordings](#8-recordings)
9. [Recording](#9-recording)
10. [Replay and comparison](#10-replay-and-comparison)
11. [Known differences](#11-known-differences)
12. [Gates, skips and the report](#12-gates-skips-and-the-report)
13. [The command line](#13-the-command-line)
14. [What stays in each project](#14-what-stays-in-each-project)
15. [Adoption](#15-adoption)
16. [Open decisions](#16-open-decisions)
17. [Appendix: defects the survey turned up](#17-appendix-defects-the-survey-turned-up)

## 1. What an oracle is

The Looms already share a sentence for it: the expected answers come from the
real thing, not from another implementation that might share our
misconceptions.

In practice an oracle is a loop of five steps:

1. **Provision** the real system reproducibly from pinned media.
2. **Ask** it a question with known inputs.
3. **Record** what it answers, with enough provenance to trust and repeat it.
4. **Replay** the same question on our implementation.
5. **Hold** the two to each other, and let the list of excused differences
   only shrink.

Every project surveyed does all five. They differ in how the question is asked
and in what an answer looks like, and that is where the generalization has to
be made.

## 2. What the five projects do today

### 2.1 Two shapes of question

| Shape | Projects | The question | The answer |
|---|---|---|---|
| **Probe** | WinLoom, MacLoom, AmiLoom | A small program of ours, run inside the real system, that calls one area of its API | Lines of `function / arguments / result` the program writes out |
| **Invocation** | retrochains, caturra | An input (a C or Java source) handed to the real tool | The tool's output files, streams and exit code |

A third shape appears as a side line in all three Looms and in caturra:

| Shape | Where | The question | The answer |
|---|---|---|---|
| **Program** | WinLoom corpus and catalog, MacLoom corpus, AmiLoom commands, caturra sweep | A real third-party program, unmodified, with scripted input | Console output, exit code, a screen, the files it changed, or a verdict |

The three are one thing seen from different distances: a **stimulus** is given
to the reference, and a set of **observations** comes back. The spec is built
on that, with the three shapes as kinds of case.

### 2.2 Side by side

| | WinLoom | MacLoom | AmiLoom | retrochains | caturra |
|---|---|---|---|---|---|
| Reference | Windows 3.1 retail; Windows 95 OSR2 | Mac Plus ROM v3 + System 6.0.8 | Kickstart 40.70 + Workbench 3.1 | Borland C++ 2.0, Microsoft C 5.0 | OpenJDK 11 (Temurin) |
| Host | DOSBox 0.74-3; QEMU 8.2.2 | MAME 0.264 | FS-UAE 3.1.66 | DOSBox 0.74 under `faketime` | Native process |
| Media | Fetched; some hashes pinned in git, the Windows one only cached | System fetched and pinned; ROM supplied by the user, identified by checksum | All supplied by the user, identified by structure | Fetched, pinned by hash | Whatever `javac` is on `PATH` |
| Variant axes | display x mode x variant, plus per-probe machine tweaks | machine x system x depth x boot disk (one point built) | machine config (one point built) | family x release; flags are per case | none |
| Unit | probe (~830) | probe (63) | probe (36), plus 4 command corpora | fixture (4,243 + 4,107) | inline test (67k lines), 129 recorded features, corpus sweep |
| Way out of the guest | File on a host-mounted C:; COM1 on Win95 | Guest RAM, read by a MAME Lua script | File on a host-mounted volume | Files in a mounted work directory | stdout, stderr |
| End of run | Probe calls `ExitWindows` | Sentinel record, then power off; fixed time budget | `.done` file | Batch file exits | Process exits |
| Recording | `fixtures/<probe>[-<display>].json` | `fixtures/<probe>.json` | `fixtures/<probe>.json` | `expected/<family>/<RELEASE>.toml`, hashes only | Mostly not stored: the JDK is run live |
| Probe binary at replay | Rebuilt, byte-stable | Rebuilt locally, hash in fixture but unchecked | Committed, hash checked | n/a | n/a |
| Comparison | Exact, keyed by (function, args, nth) | Exact, positional | Exact, keyed by (function, args, nth) | Hash equality per output file | Byte-exact stdout and stderr |
| Tolerance | Timings only, per fixture | None | None | "Advisory" outputs by file extension | None |
| Excused differences | `KNOWN_GAPS` in Rust, ~340 | `KNOWN_GAPS` in Rust, 17 | `KNOWN_GAPS` in Rust | None: corpus is kept 100% green | Pin macros, each required to appear in the language spec |
| Ratchet | Fully-agreeing gap fails | Same | Same | Prose baseline in `CLAUDE.md` | A pin fails if either side changes |
| When the reference is absent | Replay runs from committed fixtures | Replay silently skips unbuilt probes | 15 probes skip without the user's ROM | `ours` runs from manifests | Tests skip unless `CATURRA_REQUIRE_JDK=1` |
| Automated gate | None for replay; knowledge base only | None | `pnpm check`, run by hand | None | CI runs the differential suite |

### 2.3 What is already the same

These hold in three or more of the five, and the spec adopts them as they are:

- **The record.** `function`, `args`, `result`, all strings, identical in the
  three Looms. MacLoom states it took WinLoom's "field for field".
- **Only the recorder writes a recording.** Nothing is typed by hand or
  derived from our own implementation.
- **The same binary runs twice.** The probe that recorded is the probe that
  replays.
- **Nondeterminism is removed where it arises**, by the probe or by pinning
  the environment, and never by a comparer that forgives.
- **Exact comparison** is the default and nearly the only mode.
- **A list of excused differences that only shrinks**, each with its reason.
- **Proprietary bytes never enter git.** Media sits in an ignored cache; what
  is committed is a hash, a reduction, or our own probe's output.
- **Staged, cached provisioning**: media, toolchain, install, build, record.
- **A scratch copy per run**; the installation is never changed by a run.
- **Evidence labels** in the knowledge bases: Documented, Measured, Read out,
  Inferred, Refused.

### 2.4 Where they differ for no reason

These are the things standardizing would fix:

- **The words collide.** "Fixture" is the recording in the Looms and the
  question in retrochains. "Manifest" means two different files inside
  retrochains alone. "Survey" means three things in MacLoom. "Variant" is an
  installation layer in WinLoom and an edited game drive in petz.js.
- **Provenance is uneven.** No recording anywhere carries a schema version.
  WinLoom's 3.1 fixtures carry no probe hash; retrochains' manifests carry no
  hash of their inputs or of the compiler archive; AmiLoom omits its disk
  hashes; hash algorithms vary (SHA-1, SHA-256).
- **Nothing detects a stale recording**, in any project.
- **Per-case configuration lives in code.** WinLoom keeps about a dozen tables
  of probe names (`PER_DISPLAY`, `FROM_CORPUS`, `BOX_KEYS`, ...), several
  duplicated between the JavaScript recorder and the Rust replay.
- **Excused differences live in source**, at function granularity. An entry
  can mask a new regression inside the same function (AmiLoom), and a gap
  that gets worse goes unnoticed (MacLoom).
- **A skipped check reports as a passed one**, except in caturra, which found
  this out the hard way.
- **Reproducibility is a manual habit** (MacLoom records twice by hand) or a
  hope (AmiLoom's roadmap). Only WinLoom's Windows 95 path and retrochains'
  `verify --toolchain oracle` check it.
- **Each project re-solved headless emulators**: Xvfb, SDL dummy drivers,
  process-group kills, timeouts, completion signals.
- **Logic is duplicated across languages** wherever both sides must normalize
  the same way (AmiLoom's disk-block reduction exists in JavaScript and Rust).

## 3. Principles

P1. **The reference is the real thing.** A host that patches or replaces part
of the reference is not an oracle (MacLoom's rule against Basilisk II). A
second implementation is at best a cross-check.

P2. **Recordings are written only by the recorder.**

P3. **The stimulus that recorded is the stimulus that replays**, checked by
hash.

P4. **Remove nondeterminism at its source.** A probe writes only stable
values; an invocation runs in a pinned environment. The comparer normalizes
nothing unless the case declares it, and then one implementation serves both
sides.

P5. **Exact unless declared.** Any tolerance is written in the case, per
observation, with a reason.

P6. **Every excused difference has an owner, a reason and a count**, and the
list only shrinks.

P7. **A skip is not a pass.** Skips are counted, named and can be forbidden.

P8. **A recording says where it came from**, completely enough to rebuild the
reference and ask again.

P9. **Nothing proprietary is committed.** Storage of each observation is
chosen with that in mind.

P10. **A reference can be wrong, flaky or leaky.** The kit has a place to say
so, distinct from "our implementation is wrong".

P11. **Replay needs as little as possible.** No emulator, no toolchain, and
media only where a case declares it.

P12. **Declared, not hard-coded.** What a case needs is written beside the
case, once, and read by both the recorder and the replay.

## 4. Vocabulary

The kit's words, chosen to avoid the collisions in 2.4.

| Term | Meaning |
|---|---|
| **Reference** | The real system treated as ground truth |
| **Subject** | Our implementation, held to the reference |
| **Media** | The pinned inputs a reference is built from: disks, ROMs, archives |
| **Host** | The emulator or runtime the reference runs on |
| **Installation** | A built, ready-to-run reference; never changed by a run |
| **Configuration** | A named, fully specified reference: media + host + installation + options |
| **Case** | One question: a stimulus and the observations wanted |
| **Suite** | A named set of cases that share settings |
| **Stimulus** | What a case gives the reference: a probe, an input, a program, a timeline |
| **Observation** | One named thing that came back |
| **Record** | One `function / args / result` line; an element of a records observation |
| **Recording** | The reference's observations for one case on one configuration |
| **Record** (verb), **replay** | Run a case on the reference; run it on the subject |
| **Gap** | An excused difference, with a kind and a reason |
| **Report** | The machine-readable result of a full replay |

Mapping from today's words:

| Kit | WinLoom | MacLoom | AmiLoom | retrochains | caturra |
|---|---|---|---|---|---|
| Configuration | display + mode + variant | machine + system | config | family + release | the reference JDK |
| Case | probe | probe | probe; corpus step | fixture | differential test; feature |
| Recording | fixture | fixture | fixture | manifest (`expected/...toml`) | (live); `expected` in `features.json` |
| Stored bytes | n/a | n/a | n/a | goldens in `artifacts/` | n/a |
| Record (verb) | record | record | record | capture | record |
| Reproduce | (Win95 only) | record twice | n/a | materialize; `verify --toolchain oracle` | re-run on mismatch |
| Replay | replay | replay | replay | `verify --toolchain ours` | the test |
| Gap | known gap | known gap | known gap | (absent) | pin, divergence |

## 5. The reference

### 5.1 Media

Every input is declared in one committed file. There are three ways media
arrives, and all five projects use at least one:

| Source | Meaning | Today |
|---|---|---|
| `fetch` | Downloaded from a URL and held to a SHA-256 | MacLoom System, retrochains archives, WinLoom Win32s |
| `supply` | The user provides it; the kit identifies it | Mac ROMs, all Amiga media |
| `tool` | A pinned toolchain or host: version plus hash or commit | Open Watcom, Retro68 image, vbcc, MAME, a JDK |

```toml
[media.system-608]
source = "fetch"
url    = "https://archive.org/download/mac_MacOS_6.0.8/MacOS_6.0.8_System_Startup.img"
sha256 = "464ff9b8a55b0a8fe10d394b411f9c753fcd9d477c0d2f1118ce9927b19bee54"

[media.rom-plus]
source   = "supply"
identify = "mac-rom"            # a project plug-in; see section 14
accept   = ["4d1f8172"]         # the identities this configuration allows

[media.jdk]
source  = "tool"
command = "javac"
version = "11.*"                # checked, and the exact version is recorded
```

Rules:

- A fetched item whose hash does not match is refused. `media pin` records a
  new hash on purpose, so the change is a reviewable diff (petz.js's `--pin`).
- **Every fetched item has a committed hash.** WinLoom's Windows 3.1 media is
  the exception today; its hash lives only in an ignored cache.
- A supplied item is identified by content, never by file name. Identification
  is a plug-in because it is format-specific (Apple's ROM checksum, the Amiga
  RomTag scan). The plug-in returns an identity string and a SHA-256.
- Media lives in `oracle/.cache/`, which is ignored. The kit refuses to run if
  that path is tracked by git.
- All hashes are SHA-256.

### 5.2 Hosts

A host is driven through one interface. The kit ships drivers for the hosts in
use: DOSBox, DOSBox-X, QEMU, MAME, FS-UAE, and a native process.

A driver must provide:

| Capability | Meaning |
|---|---|
| `identify` | Name and exact version, for provenance |
| `start(run)` | Launch headless with the configuration's options and the run's scratch state |
| `await` | Block until the run's completion signal, the host's exit, or the timeout |
| `collect` | Hand back what the transports captured |
| `stop` | Kill the whole process group; never ask the guest to quit |

A driver may also provide `input` (keys, pointer), `screen` (a frame grab),
`pause` and `snapshot`. A case that needs a capability its configuration's
host lacks is an error at load time, not at run time.

The kit owns the parts every project rewrote:

- Headless display: `SDL_VIDEODRIVER=dummy` where the host allows it,
  otherwise a private Xvfb with an allocated display number. Fixed display
  numbers (`:93`, `:94`) are why petz.js cannot run two sessions at once.
- Timeouts, with the tail of the host's log in the error.
- Fresh host state per run (config, NVRAM, save-state directories).
- Parallel runs, bounded by `--jobs`.

Host options that affect what is observed (cycle count, accuracy, CPU model,
RAM, clock) are part of the configuration and are recorded.

### 5.3 Installations

An installation is built from media by a staged recipe. Each stage is cached
and can be run alone.

- **Prefer the vendor's own installer, unattended** (WinLoom, petz.js). Where
  that cannot be automated, a recipe that reproduces what the installer does
  is allowed (retrochains, AmiLoom's `install: copy`), and the recording says
  which was used.
- Recipe steps are project plug-ins. The kit supplies the common ones:
  extract an archive, copy from a disk image, write a file, run a command in
  the host.
- The finished installation is **fingerprinted**: every file's path, size,
  SHA-256 and the stage that produced it. The fingerprint is committed.
  petz.js's `installation.json` and retrochains' `.sha256` are the two
  existing forms.
- Files the installer writes from the clock are listed as `volatile`, each
  with a reason. They are recorded and not held.
- `install --check` rebuilds or re-reads the installation and fails on a
  missing, changed or added file.
- The fingerprint's own SHA-256 is the installation's identity in a recording.

### 5.4 Configurations

A configuration names one complete reference. Projects with axes declare them
and name the points they use.

```toml
[configuration.vga-standard]
label        = "Windows 3.1 (Retail), VGA, standard mode"
media        = ["windows-31"]
host         = "dosbox"
installation = "drive-c"
options      = { machine = "svga_s3", memsize = 16, cycles = "max", mode = "standard" }

[configuration.vga-enhanced]
extends = "vga-standard"
options = { mode = "enhanced" }
```

- One configuration is the **default**. A case with no `configurations` key is
  recorded on the default only.
- A case may ask for several configurations or a pattern (`"*-enhanced"`).
  This replaces WinLoom's `PER_DISPLAY` and `PER_SOUND` tables.
- A case may override options for itself (`without = ["coprocessor"]`). The
  override is recorded. This replaces `WITHOUT_COPROCESSOR` and
  `WITHOUT_SOUND_BLASTER`.

## 6. Cases

### 6.1 Identity

A case has an **id**: a path-like slug, unique in the project and stable when
the case moves on disk (`gdi/strings`, `c/expressions/3160-mixed-cmp-and-obj`).
The id is what gaps, the report and the knowledge base cite.

A case has a **hash**: the SHA-256 over everything that determines what the
reference is asked. For a probe that is the built binary and its sidecars; for
an invocation, the input files and the invocation; for any case, its timeline
and option overrides. The hash is stored in each recording. It is how a stale
recording is detected and how a cached one is keyed.

### 6.2 Definition

A case is defined by convention plus an optional sidecar, so a simple case
needs no configuration at all.

- **Convention**: `oracle/cases/<suite>/<name>.c` is a probe case named
  `<suite>/<name>`, on the default configuration, observing records, compared
  exactly.
- **Sidecar**: `<name>.toml` states anything else.
- **In code**: a case may be constructed through the library instead of from
  files. caturra's 67,000-line file of inline tests stays as it is; each macro
  builds a case and hands it to the kit.

```toml
# oracle/cases/user/sndplay.toml
about          = "What PlaySound does with a missing file"
configurations = ["vga-sound", "vga256-sound"]
timeout        = 300
needs          = []                       # media needed at replay; see 10.4

[[timeline]]
when  = { record = "posted" }             # or { after = "5s" }, { tick = 300 }
do    = { click = [410, 237] }
```

### 6.3 Probe cases

A probe is a program of ours that runs inside the reference and writes
records. The kit specifies its contract; each platform keeps its own
`probe.h`.

**The probe library must offer:**

| Call | Purpose |
|---|---|
| `probeOpen` | Start a run |
| `probe(function, args, result)` | Write one record |
| `probeNote(text)` | Start a section; later records carry it |
| `probeEnd` | Write the end marker and end the run |

**Rules, each learned in at least one project:**

- **The probe must not be a plausible place for a discrepancy to begin.** It
  depends on as little of the system as it can. No `sprintf`: WinLoom's
  `wsprintf` bug once corrupted every record.
- **Silence is the failure mode.** If what the probe needs is broken, it
  writes nothing. It must never write wrong data.
- **Records are durable as written.** A crash leaves every record before it.
- **`args` identifies the record.** It carries everything that was varied.
- **A run ends with the end marker.** A recording without one is rejected.
- **No handle, pointer, address or clock value is recorded**, except through
  the conventions in 7.2.
- **Building is reproducible.** The same source gives the same bytes: pinned
  toolchain, pinned timestamps, relative paths (WinLoom already does this).

**The wire format** is fixed, so one parser serves every project:

```
function <TAB> args <TAB> result <EOL>
```

- `\\`, `\t`, `\r`, `\n` are escaped inside a field.
- `EOL` is LF, CR or CRLF; the parser accepts all three.
- A function of `#` is a section marker.
- The last line is the end marker: function `#end`, result `ok`.
- The text encoding is declared per configuration (ASCII, Latin-1,
  Mac Roman).

The kit ships test vectors for the format, so each `probe.h` and each parser
can be checked against them.

**Transports** carry the bytes out of the guest. The wire format does not
change with the transport.

| Transport | Used by |
|---|---|
| A file on a host-shared volume | WinLoom, AmiLoom |
| A serial port | WinLoom on Windows 95 |
| A block of guest memory, published at a known address | MacLoom |

### 6.4 Invocation cases

An invocation hands inputs to a tool of the reference and observes what comes
out. retrochains' `invocation.<family>.toml` is nearly the form already:

```toml
about  = "Mixed comparison and bitwise and, small model"
inputs = ["HELLO.C"]

[[step]]
tool = "bcc"
args = ["-c", "-ms", "HELLO.C"]

[[step]]                                   # today's asm_args
tool = "bcc"
args = ["-S", "-ms", "HELLO.C"]
observe = { "*.ASM" = "advisory" }
```

- Steps run in order in one session; the first failure ends the run.
  `asm_args` and `link_args` become steps.
- **The environment is pinned by the configuration**: clock, time zone, input
  modification times, mount points, working directory. retrochains' `FakeTime`
  and mount layout move from Rust into the configuration.
- A case states what is expected to happen, including **rejection**. A case
  whose reference run fails is a valid case; retrochains has none today
  because its scripts delete them, and caturra's `differential_reject!` and
  `differential_wording!` show why they are worth having.
- One case can be recorded on several configurations. Where the invocation
  itself differs by configuration (`bcc -ms` against `cl /AS`), the case has
  one invocation per configuration family, as retrochains does now.

### 6.5 Program cases

A program case runs a real third-party program unmodified. The program is
media: pinned by hash, never committed.

- **Definition**: a sidecar with no source beside it that names a
  `program`, a media item, is a program case. That media, as it is
  fetched into the cache, is its stimulus; `with` names more media handed
  to the host beside it, a program's own files, in order. Building it
  fetches them and holds them to their hashes; its hash is over all of
  them and the timeline.
- **The host is handed** `{with}`, their paths joined by `:`, and
  `{timeline}`, the timeline as JSON. retroracle does not play a timeline
  itself: a host whose arguments take `{timeline}` plays it, and a case
  with a timeline is refused on a host that is given none.

```toml
# oracle/cases/games/bridge.toml
program        = "game-bridge"            # [media.game-bridge] in oracle.toml
with           = []
[[timeline]]
at      = 20                              # seconds after the program starts
picture = "first"
```

- Steps are commands with arguments, or a timeline of input.
- Observations are whatever can be seen from outside: console and exit code
  per step (AmiLoom commands), a screen at a tick (MacLoom's first screens),
  the files changed (WinLoom installers, MacLoom volumes), or a verdict
  (caturra's sweep).
- A suite of program cases is a **corpus**. Corpus results are usually a
  score, so a corpus may be marked `report-only`: it is run and counted but
  does not gate.

### 6.6 Timelines

A timeline is scripted input. One format serves recording and replay, so the
steps are never written twice (WinLoom's `--then` flags and `BOX_KEYS` table
are the same information kept in two places).

- A step fires on a **record** (`when = { record = "posted" }`), on **guest
  time** (ticks or frames), or as a last resort on **wall-clock time**.
- Actions: key down, up or press; pointer move, button, click; take a screen;
  swap a disk.
- The timeline is part of the case hash and is copied into the recording.
- **Prefer input made inside the guest.** AmiLoom's `input.device` events and
  MacLoom's `PRBI` timeline need no host scripting and are exactly
  repeatable. Host-injected input is for what the guest cannot do to itself:
  system-modal boxes and unmodified programs.

## 7. Observations

### 7.1 Kinds

A recording holds named observations. Each has a kind, a storage form, a
comparator and a level.

| Kind | Content | Used by |
|---|---|---|
| `records` | The probe's records | The three Looms |
| `exit` | Exit code or status | retrochains, caturra, AmiLoom commands |
| `stream` | stdout, stderr, console | caturra, AmiLoom commands, retrochains |
| `file` | One output file | retrochains |
| `tree` | Files added, changed and removed against the installation | WinLoom installers, MacLoom volumes, AmiLoom |
| `screen` | A picture, or a region of one | WinLoom, MacLoom corpus |
| `trace` | A timed list of device events | WinLoom OPL writes |
| `timing` | A measured duration | WinLoom, MacLoom |
| `verdict` | A classified outcome | caturra sweep, WinLoom catalog |

Pixels, glyphs and structures that a probe reads through the API are ordinary
records. All three Looms hex-encode bitmaps into `result`, and that stays.

### 7.2 Removing nondeterminism in records

These conventions are taken from the probes as written. The kit standardizes
the spelling so recordings read alike.

| Problem | Convention | Example |
|---|---|---|
| A handle or pointer | A symbolic name, or what it points at | `W1`, `S`, `nil` |
| An address | Reduce it to the property that matters | `align=0 took=8` |
| Bytes that vary inside a dump | Mask with `..` per byte | `0263........8023` |
| A duration | A predicate, not a count | `within a tick` |
| An ordering | Record sign only | `-1`, `0`, `1` |
| Scheduling | An order log | `p1,c1,p2,c2` |
| A value the boot left | Leave it out, or record it and declare a gap of kind `artefact` |

A probe is not finished until two recordings of it are identical (9.3).

### 7.3 Storage

How an observation is kept is chosen per observation, mostly by what may be
committed.

| Storage | Kept in git | For |
|---|---|---|
| `full` | The content | Our own probe's records; a tool's stdout |
| `hash` | Size and SHA-256 | Proprietary or bulky bytes: compiler output, file contents |
| `reduced` | The output of a named reducer | Screens as 16-colour runs or per-tile hashes; disk blocks with dates zeroed |

- With `hash`, the bytes go to an ignored byte cache, addressed by hash.
  This is retrochains' `artifacts/`. The cache can always be rebuilt by
  `reproduce`.
- A **reducer** is a named, versioned function that both sides run. There is
  one implementation. Its name and version are stored with the observation.
  A reducer exists so that nothing proprietary can be rebuilt from what is
  committed (WinLoom's tile hashes) or so that incidental bytes are dropped
  (AmiLoom's block map).

### 7.4 Comparators

| Comparator | Passes when |
|---|---|
| `exact` | Equal. The default |
| `within` | A number is inside a stated relative or absolute tolerance. For `timing` |
| `at-most` | A count of differing units is at or below a stated number. For `screen` |
| `normalized` | Equal after a named normalizer has run on both sides |

- `normalized` exists for cases like javac printing a temporary path. The
  normalizer is declared in the case and is one implementation.
- There is no global slack. petz.js's `SLACK = 12` would be an `at-most` on
  each case.
- A failed comparison reports the first difference in the observation's own
  terms: the record, or the byte offset with a hex window.

### 7.5 Levels

| Level | Effect |
|---|---|
| `gating` | A difference fails the case. The default |
| `advisory` | A difference is reported and counted, and does not fail |

retrochains hard-codes advisory by file extension (`.ASM` always; `.EXE` and
`.MAP` unless the tool is a linker). That becomes a rule in the suite's
settings, where it can be seen and changed. The kit warns about a case with no
gating observation; retrochains has 105 of them.

## 8. Recordings

### 8.1 One file

One recording holds one case on one configuration. It is canonical JSON:
sorted keys, fixed indentation, no timestamp. Two recordings of the same thing
are byte-identical.

```json
{
  "oracle": 1,
  "case": "kernel/strings",
  "caseHash": "sha256:ce009e4d...",
  "configuration": "vga-standard",
  "reference": {
    "label": "Windows 3.1 (Retail) (3.5-1.44mb), VGA, standard mode",
    "media": { "windows-31": "sha256:1669bd0a..." },
    "installation": "sha256:5c1e...",
    "installedBy": "vendor",
    "host": { "name": "dosbox", "version": "0.74-3" },
    "options": { "machine": "svga_s3", "memsize": 16, "cycles": "max", "mode": "standard" }
  },
  "recorder": "1.0.0",
  "timeline": [],
  "observations": {
    "records": {
      "kind": "records",
      "storage": "full",
      "value": [
        { "function": "lstrlen", "args": "\"hello\"", "result": "5", "section": "lstrlen" }
      ]
    }
  }
}
```

An invocation's observations, for comparison:

```json
"observations": {
  "exit":      { "kind": "exit",   "storage": "full", "value": 0 },
  "stdout":    { "kind": "stream", "storage": "hash", "level": "advisory",
                 "size": 148, "sha256": "8ef9776a..." },
  "HELLO.OBJ": { "kind": "file",   "storage": "hash",
                 "size": 231,  "sha256": "75aff7b1..." }
}
```

Notes:

- The record object is today's, unchanged: `function`, `args`, `result`, and
  the optional `section` WinLoom already writes.
- `oracle` is the schema version. No recording has one today.
- `reference` is complete enough to rebuild the configuration. Free-text host
  strings (`"dosbox, standard mode"`) become structured.
- retrochains' `mtime` field is dropped: it is a pinned constant and belongs
  in the configuration.

### 8.2 Where recordings live

Each suite chooses:

| Layout | Form | For |
|---|---|---|
| `files` | `oracle/recordings/<configuration>/<case>.json` | The Looms |
| `bundle` | One file per suite and configuration, one line per case, sorted by id | retrochains |
| `cache` | Not committed; kept in the ignored cache, keyed by case hash and reference identity | caturra |

- `bundle` is for scale. retrochains has 21,050 files in 17,076 directories
  and already recommends git tuning. One sorted line per case keeps diffs
  local without the file count.
- `cache` is what makes a **live** reference fit the same model. caturra runs
  the JDK on every test. With a cache keyed by case hash and JDK identity, the
  JDK runs once per case per JDK. The cache is never the only evidence in CI:
  see 12.2.
- The default configuration's recordings need no suffix or directory in a
  project that has only one configuration.

### 8.3 Staleness

A recording is **stale** when its case hash no longer matches the case, or its
reference identity no longer matches the configuration. `status` lists stale,
missing and orphaned recordings. A stale recording fails the gate (12.1).

This is the check no project has. It is what lets MacLoom and WinLoom rebuild
probes locally without committing binaries: a probe that builds to different
bytes is caught before it is replayed.

## 9. Recording

### 9.1 A run

1. Resolve the case and its configurations.
2. Build the stimulus if needed, and compute the case hash.
3. Make a scratch copy of the installation. Copy-on-write where the host or
   file system allows (QEMU `snapshot=on`, reflinks); a plain copy otherwise.
4. Place the stimulus and arrange for it to start with no operator.
5. Start the host. Play the timeline. Wait for completion.
6. Collect through the transports. Validate: the end marker is present, every
   record parses, the encoding is clean.
7. Apply storage: hash, reduce.
8. Write the recording.

Step 4 is where the projects are most different, and it is a plug-in: WinLoom
sets `shell=` in `SYSTEM.INI`, MacLoom patches boot-block names, AmiLoom
writes `User-Startup`, retrochains writes a batch file.

### 9.2 Completion

A run ends in exactly one of these ways:

| Outcome | Meaning |
|---|---|
| `complete` | The completion signal arrived and the output validates |
| `silent` | The host ran and the stimulus wrote nothing |
| `truncated` | Records arrived and the end marker did not |
| `timeout` | No completion signal within the budget |
| `host-failed` | The host exited or crashed first |
| `invalid` | Something was written that is not the wire format |

Only `complete` writes a recording. The others keep the scratch state and the
host log for inspection.

A completion signal is preferred to a fixed time budget. MacLoom runs every
probe for a fixed number of emulated seconds because its probes power off into
a screen that never exits; a driver-level hook on the end marker would end the
run when the probe does.

### 9.3 Reproducibility

- `record --twice` records two times from separate scratch copies and writes
  only if they are identical. It is the default for a case that has no
  recording yet.
- `reproduce` records again and compares against what is committed, writing
  nothing. It answers "does my reference still agree?" This is retrochains'
  `materialize` and `verify --toolchain oracle`.
- A reference known to be flaky can declare a retry count. A reference that
  gives two different answers is reported as `unstable`, which is not a
  subject failure. caturra reached this rule after the JDK crashed under load.

### 9.4 Changing a recording

`record` on a case that already has a recording prints what changed, by
observation and record, before it writes. `record --check` prints and does not
write. Nothing guards against an accidental re-recording today except reading
the git diff.

## 10. Replay and comparison

### 10.1 The subject adapter

The kit does not know how to run the subject. A project gives it one of:

- **A command.** The kit calls it with the case, the configuration and an
  output directory. The subject writes its observations in the wire format
  and file layout of 6.3 and 7.1. Suits retrochains, whose subject is already
  a set of command-line tools.
- **A library call.** The project's test harness runs the subject in-process
  and hands the kit the observations. Suits the Looms and caturra, which
  replay inside `cargo test`.

In both, **the kit does the comparison**. A project supplies observations and
never writes its own comparer. This removes the duplicated record parsers and
the three slightly different pairing rules.

### 10.2 Matching records

Records are paired by `(function, args)` and occurrence, in order, as WinLoom
and AmiLoom do. Then:

- A record the reference has and the subject lacks is a difference.
- **A record the subject has and the reference lacks is a difference.**
  AmiLoom does not detect this today.
- Order across different keys is checked unless the case declares
  `unordered`.

Each record ends as one of: `agreed`, `disagreed`, `missing`, `extra`, or
`unimplemented` (the subject said it does not do this yet, which WinLoom
already distinguishes).

### 10.3 What replay must not need

Replay needs the recording and the stimulus, and by default nothing else: no
host, no toolchain, no media.

### 10.4 What replay may need

A case declares media the subject legitimately uses at replay: AmiLoom needs
ROM font glyphs for 15 probes, MacLoom needs the System file, WinLoom runs on
the installed tree.

```toml
needs = ["rom-a4000", "installation"]
```

Without it the case is **skipped**, by name and with the reason. This replaces
`NEEDS_KICKSTART` and `NEEDS_FONTS`.

### 10.5 The probe binary at replay

The binary replayed must hash to the recording's case hash. A project chooses
how it gets there:

- **Commit the binary** beside the recording (AmiLoom). Replay needs no
  toolchain. The binary is our own code, so this is allowed.
- **Rebuild it** (WinLoom, MacLoom). Replay needs the toolchain, and the build
  must be reproducible.

A missing or mismatched binary is a failure, never a skip. MacLoom's replay
currently passes with nothing built.

## 11. Known differences

### 11.1 One file of data

Gaps move out of source code into `oracle/gaps.toml`.

```toml
[[gap]]
case   = "quickdraw/copybits"
where  = { function = "scale" }
kind   = "gap"
agree  = "5/7"
reason = "As stretch:cols: the two copies 48 wide"

[[gap]]
case   = "exec/execbase"
where  = { function = "LibList", args = "first" }
kind   = "artefact"
reason = "The reference's first is FS-UAE's own uae.resource"

[[gap]]
case   = "lang/switch-on-long"
kind   = "divergence"
direction = "stricter"
cite   = "specs/LANGUAGE.md#divergences-from-javac"
reason = "Refused at compile time; javac accepts and fails at run"
```

`where` narrows the gap to an observation, a function, or particular `args`
(with a trailing `*` for a prefix, as WinLoom's differences files allow). With
no `where`, the gap covers the whole case.

### 11.2 Kinds

One list holding everything hides what the entries mean. AmiLoom's
`KNOWN_GAPS` mixes "we do not do this yet" with "the emulator put that there".

| Kind | Meaning | Whose problem |
|---|---|---|
| `gap` | The subject is wrong; to be fixed | Ours |
| `divergence` | The subject differs on purpose. Needs `direction` and `cite` | Nobody's; documented |
| `artefact` | The difference comes from the host or the boot state, not the system | The reference setup |
| `unstable` | The reference does not answer the same way twice | The reference |
| `revoked` | The reference's answer is believed wrong. Needs evidence | The reference |

`divergence` with `cite` is caturra's rule that every pin appears in the
language spec. `revoked` is machinery's revocation list.

### 11.3 The ratchet

These all fail the gate:

1. A difference no gap covers.
2. A gap whose records now all agree. The entry must be removed.
3. A gap whose `agree` count has changed in either direction. Better: update
   the number, and the diff shows progress. Worse: a regression inside an
   excused function, which today passes in MacLoom and AmiLoom.
4. A gap that names a case, observation or function that does not exist.
5. A `divergence` whose `cite` does not resolve.

`agree` is required for a `gap` that covers more than one record. It is the
count MacLoom already writes into the reason text by hand ("5 of 7 records"),
made checkable.

### 11.4 Differences between two references

WinLoom also compares runs on two bases (the real installation against a
Microsoft-free asset bundle) and keeps a list of expected differences. That is
the same mechanism with a different pair: `sweep <configuration-a>
<configuration-b>` compares recordings or replays across two configurations
against a gaps file of its own.

## 12. Gates, skips and the report

### 12.1 The gate

`verify` passes only when all of these hold:

- No recording is stale, and no committed recording is orphaned.
- Every case that ran passed, with gaps applied by the ratchet.
- The gaps file is consistent (11.3).
- The wire-format test vectors pass for the project's parser.
- No case was skipped, when `--no-skips` is set.

### 12.2 Skips

A case is skipped only for a declared reason: media named in `needs` is
absent, or a `cache` recording is absent and the reference is unavailable.

- Skips are counted and listed in every run's summary.
- `--no-skips` (or `ORACLE_REQUIRE=1`) turns any skip into a failure. CI sets
  it wherever the media can lawfully be present. This is
  `CATURRA_REQUIRE_JDK`, generalized.
- A debug or sample run that covers a subset says so. It reports
  "7 of 1,072 cases", not "ok".

### 12.3 Selftest

`selftest` damages a recording in memory and requires `verify` to fail. It
answers the question caturra's `--self-check` was written for: whether a clean
run could have reported anything. WinLoom's gap list once threw
unconditionally and left stale entries green.

### 12.4 The report

A full replay writes `conformance.json`. The three Looms already write one
each, in three shapes, and their knowledge bases read it.

```json
{
  "oracle": 1,
  "subject": "git:3f2a91c",
  "cases": [
    {
      "case": "quickdraw/copybits",
      "configuration": "plus-608",
      "status": "partial",
      "records": 31, "agreed": 29,
      "functions": { "scale": { "records": 7, "agreed": 5 } },
      "gaps": ["scale"]
    }
  ],
  "skipped": [ { "case": "diskfont/glyphs", "reason": "needs rom-a4000" } ]
}
```

- Statuses are the knowledge bases' badges: `exact`, `partial`, `stub`,
  `unrecorded`.
- The report is rewritten only by a complete run with no skips. A partial run
  leaves it alone.
- Scores for `report-only` corpora go in the same file under their suite.

### 12.5 Citing a case

The knowledge bases are out of scope (section 14), and need one thing from
the kit: a stable address for evidence.

```
case:<id>[@<configuration>][#<function>[/<args>]]
```

`cite --check` resolves a list of these against the recordings. It gives
retrochains' 3,600 prose mentions of "fixture NNN" and petz.js's unchecked
probe names something to be checked against, and it gives the Looms the
record-level citation their specs reserve a field for.

## 13. The command line

| Command | Does | Replaces |
|---|---|---|
| `doctor` | Checks hosts, toolchains and media against their pins | Hand-read setup guides |
| `media fetch \| import \| check \| pin` | Acquires and verifies media | `fetch-*.mjs`, `import-media.mjs`, `check-roms.mjs`, `oracle provision fetch` |
| `install [--check]` | Builds or verifies an installation | `install-*.mjs`, `oracle provision` |
| `build [case...]` | Builds stimuli | `build-probes.mjs` |
| `record [case...] [--configuration C] [--twice] [--stale] [--check]` | Records | `record.mjs`, `xfix capture` |
| `reproduce [case...]` | Records again and compares, writing nothing | `xfix materialize` |
| `status` | Lists stale, missing, orphaned and unrecorded | (nothing) |
| `verify [--no-skips] [--jobs N]` | Replays, compares, applies gaps | `conformance.rs`, `xfix verify-all` |
| `sweep A B` | Compares two configurations | `assets_sweep.rs` |
| `report` | Writes `conformance.json` | Written by each conformance test |
| `cite --check` | Resolves evidence citations | Each knowledge base's builder |
| `selftest` | Proves the gate can fail | caturra's `--self-check` |

`record --stale` re-records everything `status` calls stale. No project has a
"re-record what changed" command today.

## 14. What stays in each project

The kit is the loop. What makes a platform that platform stays where it is, as
plug-ins:

| Plug-in | Examples |
|---|---|
| Media identification | Apple ROM checksum; Amiga RomTag scan and Amiga Forever decryption |
| Installation steps | Unattended Windows Setup; HFS volume building; floppy span repair |
| Probe library and toolchain | Each `probe.h`; Open Watcom, Retro68, vbcc |
| Stimulus placement | `shell=`; boot-block names; `User-Startup`; a batch file |
| Transports | The MAME Lua reader for guest memory |
| Reducers | 16-colour screen rows; FNV tile hashes; Amiga disk-block maps |
| Subject adapter | How each project runs its own engine |

Out of scope:

- **The knowledge-base builder.** It is shared across four projects and worth
  its own spec. MacLoom's roadmap already names it as a separate shareable
  piece. The kit supplies only the report and citations.
- **Published test-vector suites**, such as the SingleStepTests CPU vectors
  with their pass-count baselines. The answers come from someone else's
  recording, and the existing baseline files are adequate.
- **Fitting.** petz.js searches 65,536 seeds and several free parameters to
  match a screenshot. That is analysis done with an oracle, not part of one.
- **Performance measurement**, such as nes3.1's PCem tiers.
- **Static surveys** of the reference's binaries (export tables, trap tables,
  RomTags). They are deterministic scripts over media and need no host. They
  should record the same `reference` provenance block and otherwise stay as
  they are.

## 15. Adoption

Suggested order, smallest and most alike first:

1. **Formats only.** Write the JSON schemas for the recording, gaps file and
   report, and the wire-format test vectors. Nothing changes in any project.
2. **AmiLoom and MacLoom.** They are days old, nearly identical, and have one
   configuration each. Convert their fixtures, move `KNOWN_GAPS` to data, and
   extract the shared recorder and comparer from them. MacLoom gains the
   stale check and loses its vacuous pass.
3. **WinLoom.** The largest job: about 1,450 fixtures and a dozen in-code
   tables to turn into sidecars. The gain is also largest, since each table
   is currently kept twice.
4. **retrochains.** Convert 8,350 manifests to bundles, add input hashes, and
   move the pinned environment and advisory rules from Rust into
   configuration. `xfix` becomes a thin layer or goes away.
5. **caturra.** Keep the macros; put the kit's cache and gap kinds underneath.
   The gain is fewer JDK launches and a home for `unstable`.

Conversions in steps 2 to 4 are mechanical for everything except the case
hash. Existing recordings that lack a probe or input hash get one from the
current build, on the assumption that they are current; a `reproduce` run
then confirms it.

## 16. Open decisions

| Decision | Recommendation | Why |
|---|---|---|
| Implementation language | Decided: a Rust library and command line. A JavaScript binding only if a project needs one | Four of the five subjects are Rust and replay in `cargo test`; the recorders are Node scripts today and can call the command |
| Name | Decided: retroracle | "oracle" collides with each project's `oracle/` directory and retrochains' crate |
| Where it lives | Decided: its own repository, used by each project as a pinned dependency | The projects must not drift apart again |
| First consumers | Decided: PalmLoom first, which has nothing to convert; then WinLoom | The spec's own adoption order (section 15) put AmiLoom and MacLoom first; see `ROADMAP.md` |
| Commit probe binaries or rebuild them | Allow both; prefer commit for small suites | AmiLoom's replay needs no toolchain; WinLoom's 830 binaries would be heavy |
| Bundle format for retrochains | One JSON object per line | Line-local diffs, standard tooling |
| Whether `agree` counts are required | Required for multi-record gaps | Without the count, a worsening gap is invisible |
| Windows 3.1 media hash | Commit it | It is the only unpinned fetched media in the five projects |

## 17. Appendix: defects the survey turned up

These were reported while reading the projects for this spec. None has been
independently verified; each should be checked before acting on it.

| Project | Finding |
|---|---|
| retrochains | `scripts/bulk_msc_capture.sh` still looks for `manifest.toml`, renamed to `<RELEASE>.toml`. As written it would treat every capture as failed and delete the fixture |
| retrochains | The pass baseline in `CLAUDE.md` (4,129 and 4,004) is behind the corpus (4,243 and 4,107) |
| retrochains | 105 `-S`-only fixtures gate on the exit code alone, because `.ASM` is always advisory |
| retrochains | No automated gate runs `xfix verify-all`; `FIXTURES.md` says CI does |
| MacLoom | Replay skips any probe that is not built, so a clean checkout passes with nothing checked |
| MacLoom | A known gap that loses agreeing records is not detected |
| MacLoom | Comparison is positional, so one inserted record misaligns every later one |
| AmiLoom | Records the subject emits and the fixture lacks are not detected |
| AmiLoom | A gap with no arguments covers every record of that function, hiding new regressions in it |
| AmiLoom | `oracle/README.md` is stale on fixture fields, cache paths and the number of probes |
| WinLoom | The Windows 3.1 media hash is recorded only in an ignored cache |
| WinLoom | A probe recorded on a second display overwrites the first unless it is in `PER_DISPLAY` |
| WinLoom | `kb/guides/reproducing.md` points at a Jest conformance test that no longer exists |
| WinLoom | The Windows 95 fixtures have no replay |
| caturra | The reference JDK's version is not asserted locally; whatever is on `PATH` is used |
| petz.js | `probe.mjs --record` can raise a baseline with nothing to stop it |
