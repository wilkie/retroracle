# Roadmap

`SPEC.md` is what retroracle is to be. This is the order it is built in, and
who takes it up when.

`SPEC.md`'s own adoption order (section 15) began with AmiLoom and MacLoom,
the two most alike. It is changed here: **PalmLoom first, then WinLoom.**
PalmLoom has no recordings to convert and no habits to unlearn, so it can
take every format as it is written; WinLoom is the largest and the oldest,
so what serves it will serve the rest.

## Done: the parts that need no emulator

The wire format and its vectors; the recording and its canonical JSON; a
case's hash; comparison; gaps and the ratchet; `oracle.toml`; media; a host
run to its end or its budget. `README.md`, "Status".

## Phase 1 -- PalmLoom records once

What PalmLoom's phase 0 needs, built here and not there:

- **Cases.** A probe case by convention (`oracle/probes/<name>.c`), its
  sidecar where it needs one, and its hash from its built binary.
- **The recorder.** One run: a scratch state, the stimulus placed, the host
  started, the output taken, validated and written as a recording. Each
  outcome told apart: complete, silent, truncated, timed out, the host
  failed (`SPEC.md`, 9.2).
- **MAME, run.** The driver here builds MAME's command line and has not yet
  run it. A Lua script of retroracle's own that taps a write address and
  stops the machine at the end marker, for PalmLoom's records through the
  UART; MacLoom's block of memory beside it.
- **Hooks.** What is a project's own stays a program of the project's that
  retroracle runs: placing the stimulus (PalmLoom's injection), building a
  probe. Their protocol is to be written with PalmLoom's as the first.
- **`record --twice`**, and `reproduce`: a probe whose records are not the
  same each time is not yet an oracle (`SPEC.md`, 9.3).

Done when PalmLoom's `rectops` is recorded three times with the same bytes
by `retroracle record`, and no script of PalmLoom's own does what retroracle
should.

## Phase 2 -- PalmLoom replays

- **The replay's library**, as PalmLoom's conformance test uses it: every
  recording a trial, the gaps applied, skips counted and named and never
  passed (`SPEC.md`, 12.2).
- **Stale recordings found**: a case's hash against its recording's
  (`SPEC.md`, 8.3).
- **The report**, `conformance.json`, in the one shape the knowledge bases
  read (`SPEC.md`, 12.4), and `cite --check`.
- **`selftest`**: a recording damaged in memory must fail the gate.

## Phase 3 -- WinLoom

The largest job, and the reason for most of the spec: about 1,450 fixtures,
830 probes, and a dozen tables of probe names kept in the recorder and again
in the replay.

In the order that keeps WinLoom green throughout:

1. **Read WinLoom's fixtures as they are.** A converter from its fixture
   JSON to a recording, mechanical but for the case's hash, which is taken
   from the probe as built now and confirmed by `reproduce`.
2. **The replay first.** `conformance.rs` takes retroracle's comparison and
   gaps; `KNOWN_GAPS`, about 340 entries in Rust, becomes `gaps.toml`, with
   the counts WinLoom's reasons already give in words. Nothing is recorded
   again for this step.
3. **The tables become sidecars.** `PER_DISPLAY`, `PER_SOUND`,
   `FROM_CORPUS`, `BOX_KEYS`, `WITHOUT_COPROCESSOR` and the rest: each
   probe's needs written once, beside the probe (`SPEC.md`, 5.4 and 6.2).
4. **The recorder.** DOSBox as a host, with the display that is not there;
   QEMU and its monitor for Windows 95; timelines that fire on a record.
5. **What is not records.** Screens and their two reducers, the OPL trace,
   timings and their tolerances (`SPEC.md`, 7).

WinLoom's display, mode and variant become configurations; its Windows 3.1
media gets the committed hash it lacks today.

## After

MacLoom and AmiLoom, which are nearly PalmLoom's shape already; retrochains,
with bundles for its 8,350 manifests and the pinned environment out of Rust
and into `oracle.toml`; caturra, with the cache under its live JDK
(`SPEC.md`, 15).

## Open decisions

| Decision | Proposal | Why |
| --- | --- | --- |
| How a project takes retroracle | A git dependency pinned to a commit, in Cargo; the command built from the same commit | The projects must not drift apart again, and a release is more than is needed yet |
| What hooks are | Programs the project names in `oracle.toml`, given the run's directory and answering in files | The projects' recorders are Node scripts today; nothing need be rewritten to start |
| Whether probe binaries are committed | Either, by suite: committed for a few, rebuilt and hash-checked for many | AmiLoom's replay needs no toolchain; WinLoom's 830 binaries would be heavy |
| Many recordings in one file | One JSON object a line, sorted by case | retrochains has 21,050 files in 17,076 directories |
| A JavaScript binding | Only when a project needs one | petz.js is the only TypeScript subject |
| Licence | As the Looms': AGPL-3.0-or-later | To confirm |
