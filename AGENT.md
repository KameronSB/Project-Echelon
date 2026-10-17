# Agent instruction entry point

Read [AGENTS.md](AGENTS.md) for the authoritative Project Echelon instructions.
This file is a compatibility entry point; it does not duplicate or override them.

The current renderer is pinned to Bevy 0.20.0 and requires Rust 1.97.1 or newer.
Keep `ech_core` and `ech_sim` independent of Bevy. Preserve stable simulation IDs,
save formats, command admission, fixed-tick ordering and the existing HUD/input
contract during engine work.

Consult the [engine migration report](docs/bevy-0.20-migration.md) and
[UI-readiness report](docs/bevy-ui-readiness.md) before changing the compatibility
button or clipping helpers. New widget adoption is a separate screen milestone.
Run the complete checks in AGENTS.md, including direct rustfmt checks for literal
`include!` targets, and use isolated build output, saves and HUD preferences for
native verification. Do not regenerate maps or overwrite normal play data.
