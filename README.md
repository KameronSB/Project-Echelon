# Project Echelon

Project Echelon is the development name for a top-down 3D operational wargame written in Rust. Authoritative game logic is kept independent of its Bevy presentation layer.

The public title is undecided. Current candidates are:

- Iron Echelon
- Echelon: Iron Front

These candidates are provisional and are not used in package names, stable APIs, save formats, or asset formats.

## Current status

The repository currently contains:

- A four-crate Cargo workspace with a committed dependency lockfile.
- Engine-independent micro-hex coordinates with full-range `u64` distance, checked and stably ordered neighbour/ring/radius enumeration, exact integer-rounded lines, and serialization.
- An exact deterministic partition of micro hexes into 61-cell, radius-4 macro regions, with checked coordinate-producing APIs at `i32` boundaries.
- An authoritative `ech_core` micro-hex map with ordered unique tiles, minimal terrain classes, fixed-point elevation, traversability, and a deterministic radius-10 synthetic-map generator.
- A pure-Rust `ech_sim` runtime layer with stable unit identities, deterministic unit and occupancy lookup, validated one-unit-per-hex placement, a six-unit provisional scenario, and deterministic weighted movement planning.
- A Bevy 0.19 presentation prototype showing a radius-10 map of 331 raised flat-top hexes.
- `ech_app` converts authoritative fixed-point elevations into Bevy world heights, then renders deterministic plains, hills, and mountains with shared materials, lighting, and an angled orthographic camera.
- Operational-map camera controls for panning, zooming, rotating, immediately changing the viewing angle, dragging, and resetting the view, with bounded configuration and an effective camera floor at least 0.5 world units above the highest synthetic terrain.
- Six lightweight counters derived from authoritative units, with distinct provisional faction colors and elevation-aware placement.
- Height-aware mouse hover and click selection against authoritative raised tile tops, with distinct tile/unit highlights and development coordinate, elevation, and unit readouts.
- A 24-game-hour reachable-area display and stable route preview using authoritative 15-minute travel ticks, terrain entry costs, integer elevation penalties, and occupancy blocking.
- An offline map-generation placeholder; GIS generation and ingestion are not implemented.
- Automated tests for full-range coordinate extremes and ordering, exact line and macro rounding, bidirectional world-space layout, map-boundary rejection, combined camera input, headless camera key/reset wiring, idle presentation updates, concrete terrain values, selection-state and material precedence, the product title, and the map-generator command.

## Workspace

- `ech_core`: authoritative, deterministic domain code with no Bevy dependency, including the current synthetic map generator and map state.
- `ech_sim`: authoritative, deterministic runtime game and unit state with no Bevy dependency; it depends only on `ech_core` and `serde`.
- `ech_app`: Bevy-based 3D presentation and platform integration; it converts authoritative map and unit state into Bevy entities.
- `ech_mapgen`: offline map-generation tooling; currently a successful placeholder command.

Dependency flow is one-way: `ech_mapgen` and `ech_sim` depend on `ech_core`; `ech_app` depends on `ech_core` and `ech_sim`. `ech_core` and `ech_sim` remain independent of Bevy and presentation crates.

See [Architecture](docs/architecture.md) for the current technical boundaries and [Prototype scope](docs/prototype-scope.md) for implemented and deferred work.

## Running Project Echelon

Install Rust 1.95 or newer with Cargo, then run commands from the repository root (the directory containing this README and the root `Cargo.toml`). Cargo uses the checked-in `Cargo.lock`; a first build may take several minutes while dependencies compile.

### Launch the 3D map prototype

```bash
cargo run -p ech_app
```

This builds and runs the Bevy presentation application. It opens a window titled `Project Echelon` and renders the complete synthetic radius-10 micro-hex map plus six provisional unit counters. The display includes deterministic elevation, plains/hills/mountains, lighting, and an angled orthographic camera.

For 4K graphical testing on Windows, prefer a native Windows checkout and a release build so Bevy can use the hardware GPU directly. Bevy/wgpu normally chooses an available hardware backend automatically; a normal native-Windows launch does not guarantee DX12:

```powershell
cargo run --release -p ech_app
```

To request DX12 explicitly for a PowerShell session, set `WGPU_BACKEND` before launching, then remove it after the application exits:

```powershell
$env:WGPU_BACKEND = "dx12"
cargo run -p ech_app
Remove-Item Env:WGPU_BACKEND
```

If Bevy reports `llvmpipe` or warning B0006, it is using CPU software rendering rather than the GPU. This can be especially slow at fullscreen 4K even when a smaller window feels responsive.

Camera controls:

- `W`, `A`, `S`, and `D`: pan relative to the current view.
- Mouse wheel: zoom in and out.
- `Q` and `E`: rotate around the viewed map point.
- Hold `R`: immediately make the viewing angle steeper and more top-down.
- Hold `F`: immediately make the viewing angle shallower.
- Middle-mouse drag: pan by dragging the map.
- `Home`: restore the startup view.

The upper-right development overlay reports the current camera pitch in degrees. Pitch is measured above the horizontal map plane and is clamped from 25 degrees to 75 degrees; `Home` restores 40 degrees.

Selection controls:

- Move the pointer over the map: highlight the nearest in-bounds micro hex in gold.
- Left click an occupied hex: select both the hex and its authoritative occupant; the counter receives a yellow highlight.
- Left click an empty valid hex: select the hex and clear unit selection.
- Move or click beyond the generated radius-10 map: reject the coordinate; clicking clears the selection.
- Read the selected axial `q`/`r` coordinate, synthetic elevation, and selected unit's technical label, faction, and coordinate in the upper-left development overlays.

Movement planning:

- Select a unit to highlight every unoccupied traversable coordinate reachable inside the current 96-tick/24-game-hour planning horizon in green.
- Hover a reachable coordinate to preview the deterministic route in purple and display its travel ticks plus formatted game hours/minutes.
- Hover an occupied, invalid, or unreachable coordinate to receive an unavailable indication instead of a false route.
- Clicking a destination retains the existing hex/unit-selection behavior and does not move the authoritative unit.

Picking constructs a Bevy cursor ray, derives a small bounded coordinate corridor through the map's authoritative elevation range, and tests only those raised hexagonal top surfaces. Unit selection then performs one authoritative occupancy lookup for that picked coordinate. Movement queries run in pure Rust over authoritative map and unit state; Bevy only displays their ordered results. These systems use no physics engine, per-tile or per-unit colliders, or picking plugin. Close the window normally, or press `Ctrl+C` in the terminal, to stop the application. A working graphical environment and graphics adapter are required.

### Run the map-generation placeholder

```bash
cargo run -p ech_mapgen
```

This runs the offline map-generation binary. It reports that Project Echelon GIS generation is not implemented and exits successfully; it does not create map data.

### Test only the authoritative core

```bash
cargo test -p ech_core
```

This runs the micro-coordinate and macro-partition tests without launching Bevy.

### Verify the whole workspace

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

These commands, in order:

1. Check Rust formatting without modifying files.
2. Type-check every workspace crate and target.
3. Run Clippy across all targets and fail on warnings.
4. Run all workspace tests.

### Test the pure-Rust simulation layer

```bash
cargo test -p ech_sim
```

This tests stable unit identity, placement validation, occupancy, deterministic iteration, the provisional scenario, terrain/elevation travel costs, reachable areas, route outcomes, horizon boundaries, and deterministic path ties without launching Bevy.

## Deliberately not implemented

The current slice does not include movement execution, a running simulation clock, pause/speed controls, movement-order queues, alternating turns, zones of control, roads, railways, weather, combat, objectives, supply, AI, economics, technology, diplomacy, detailed unit attributes, naval or air systems, GIS ingestion, imported terrain, save files, physics, networking, final artwork, or final public branding.
