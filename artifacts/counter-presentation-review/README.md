# Counter presentation review evidence

This eight-file review set replaces thousands of generated captures in the
commit candidate set. [Results](results.json) records the checks, five native
routes, membership reconciliation, timing summary and image provenance.

These captures and successful runtime checks cover the preceding counter/input
milestone. They predate the labelled grouping buttons and admission-feedback
follow-up; see that report's separate verification section for its current status.

| Evidence | Files |
| --- | --- |
| Same 3-HQ / 1-Battalion occupied-hex fixture | [Before](before-shared.png), [compact block](after-shared.png) |
| Every physical member remains accessible | [Shared member list](shared-members.png) |
| Dense screen overlaps remain distinct | [Separate presence list](separate-presences.png) |
| Physical Ctrl selection and explicit Corps/Army actions | [Workflow preview](command-workflow.gif) |
| Paused Tactical / Formations / Macro transitions | [Zoom preview](paused-zoom.gif) |

The four PNGs retain full resolution and identical decoded RGB pixels after
lossless optimization. The 480-pixel-wide GIFs use 64 colors and are explicitly
labelled previews. The workflow shows 16 recorded command checkpoints plus the
running/paused clock; it is not a continuous recording. The zoom preserves the
26 sampled frames and timings from its full recording. Complete recordings and
original screenshots remain in the local archive.

Input used framework pointer events through production dispatch, not manual OS
gestures. Dense formation faces can still overlap; the access list exposes their
distinct identities and locations. Single-run timings include diagnostics and
do not establish a general speedup or fewer simulation entities.

## Reports and local archive

- [Compact counters and command input](../../docs/command-input-compatibility-v1.md)
- [Three-level force presentation](../../docs/force-presentation-v1.md)
- [Earlier inspector milestone](../../docs/inspector-macro-totals-v1.md)

All raw runs, full recordings, duplicate images, logs, detailed CSVs, original
analysis scripts and intermediate failures are preserved locally under:

`target/evidence-archive/presentation-captures-2026-10-03/`

The archive retains the original `command-input-compatibility-v1`,
`force-presentation-v1`, and `inspector-macro-totals-v1` folders. It is ignored
and is not required to build or test the application. Historical source and
executable snapshots remain in their existing `target` locations. Existing
tracked artifacts were left in place.

Future captures should use an ignored `target` directory. New artifact
directories are ignored by default; additions here require an explicit
`.gitignore` allowlist entry.
