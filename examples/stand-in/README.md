# A stand-in reference

A project whose reference is a shell, so that the recorder can be tried and
tested with no emulator and no media.

```
$ retroracle cases
arithmetic/sums: sh

$ retroracle record
arithmetic/sums on sh: as recorded

$ retroracle status
arithmetic/sums on sh: recorded
```

`recordings/sh/arithmetic/sums.json` is committed, as a project's are, and
retroracle's own tests hold a fresh run to it.
