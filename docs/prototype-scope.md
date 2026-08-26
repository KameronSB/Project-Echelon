# Prototype scope

## Implemented technical foundation

- A Rust 2024 Cargo workspace with a committed lockfile and three project-owned crates.
- An engine-independent `ech_core` library with no Bevy dependency.
- A project-owned `MicroHexCoord` type with full-domain `u64` distance, checked and stably ordered neighbours/rings/radius enumeration, exact integer-rounded lines, external-coordinate conversion, and serialization.
- A project-owned `MacroHexCoord` type and deterministic integer-only parent assignment for radius-4 regions of exactly 61 micro hexes.
- Checked macro-centre and owned-cell enumeration at `i32` boundaries, with stable cell ordering.
- Extensive core tests, including `i32` extremes, checked-enumeration failures and order, full-range distance, exact line values and reversal, overflow, macro boundary and tie cases, symmetry, unique ownership, and bounded exhaustive gap/duplicate checks.
- A Bevy 0.19 application window titled `Project Echelon`, with the development title isolated from crate and format identifiers.
- A synthetic radius-10 map containing 331 aligned flat-top micro-hex columns.
- Deterministic visual elevation and simple plains, hills, and mountains materials.
- A reusable column mesh, ambient and directional lighting, and an angled orthographic camera that frames the map.
- A configurable operational-camera controller with camera-relative keyboard pan, wheel zoom, keyboard yaw, immediate keyboard pitch with a degree readout, middle-mouse drag, reset, bounded spatial settings, and safety clamps, including an effective floor at least 0.5 world units above the maximum synthetic terrain height.
- Mouse hover and left-click selection using a Bevy cursor ray and a defined map plane, with radius-10 boundary rejection.
- Distinct hover and selected material highlights plus a development axial-coordinate and synthetic-elevation overlay.
- Presentation-only selection state that remains independent of authoritative simulation code.
- Unit tests for nonvisual bidirectional world conversion, edge-adjacent points, map boundaries, neighbour spacing, map size, concrete terrain classifications/heights, frame-rate-independent camera input and immediate pitch, headless R/F/Home system wiring and readout updates, camera limits and extreme-value sanitization, idle selection change detection, selection transitions, and material precedence/restoration.
- A successful `ech_mapgen` placeholder command with no GIS dependency.
- Reserved `assets/rules` and `assets/scenarios` directories.

## Next vertical-slice work

- A small authoritative scenario state connected to presentation without moving simulation rules into Bevy.

This item is planned, not implemented.

## Deferred and out of scope

- Combat, units, formations, supply, economics, technology, and diplomacy.
- Naval and air systems.
- GIS ingestion, real-world map imports, and map-generation output formats.
- Physics, a separate UI framework, and third-party picking plugins.
- Imported models, textures, trees, buildings, and post-processing.
- Detailed graphics, audio, multiplayer, save formats, and final public branding.

## Current limitations

- Terrain is a deterministic visual pattern, not authoritative terrain data.
- The displayed map is synthetic, finite, and stationary; the core coordinate and macro lattices do not yet define scenario map bounds.
- Pointer picking intersects the `y = 0` map plane rather than the variable-height terrain surfaces.
- There are no units or gameplay loop.
- `ech_mapgen` reports that GIS generation is unimplemented and creates no files.
- Successful automated tests validate geometry invariants but cannot replace visual inspection on every graphics driver and platform.
