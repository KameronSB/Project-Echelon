# Prototype scope

## Implemented technical foundation

- A Rust 2024 Cargo workspace with a committed lockfile and three project-owned crates.
- An engine-independent `ech_core` library with no Bevy dependency.
- A project-owned `MicroHexCoord` type supporting neighbours, distance, rings, radius enumeration, lines, external-coordinate conversion, and serialization.
- A project-owned `MacroHexCoord` type and deterministic integer-only parent assignment for radius-4 regions of exactly 61 micro hexes.
- Checked macro-centre and owned-cell enumeration at `i32` boundaries, with stable cell ordering.
- Extensive core tests, including negative coordinates, overflow, boundary ties, symmetry, unique ownership, and bounded exhaustive gap/duplicate checks.
- A Bevy 0.19 application window titled `Project Echelon`, with the development title isolated from crate and format identifiers.
- A synthetic radius-10 map containing 331 aligned flat-top micro-hex columns.
- Deterministic visual elevation and simple plains, hills, and mountains materials.
- A reusable column mesh, ambient and directional lighting, and an angled orthographic camera that frames the map.
- A configurable operational-camera controller with camera-relative keyboard pan, wheel zoom, keyboard rotation, middle-mouse drag, reset, and safety clamps.
- Unit tests for nonvisual axial-to-world conversion, neighbour spacing, map size, and terrain classification.
- A successful `ech_mapgen` placeholder command with no GIS dependency.
- Reserved `assets/rules` and `assets/scenarios` directories.

## Next vertical-slice work

- Hover and click selection of a micro hex.
- A minimal visual indication of the selected coordinate.
- A small authoritative scenario state connected to presentation without moving simulation rules into Bevy.

These items are planned, not implemented.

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
- There is no hover/click interaction, units, or gameplay loop.
- `ech_mapgen` reports that GIS generation is unimplemented and creates no files.
- Successful automated tests validate geometry invariants but cannot replace visual inspection on every graphics driver and platform.
