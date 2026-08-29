# Prototype scope

## Implemented technical foundation

- A Rust 2024 Cargo workspace with a committed lockfile and four project-owned crates.
- An engine-independent `ech_core` library with no Bevy dependency.
- A project-owned `MicroHexCoord` type with full-domain `u64` distance, checked and stably ordered neighbours/rings/radius enumeration, exact integer-rounded lines, external-coordinate conversion, and serialization.
- A project-owned `MacroHexCoord` type and deterministic integer-only parent assignment for radius-4 regions of exactly 61 micro hexes.
- Checked macro-centre and owned-cell enumeration at `i32` boundaries, with stable cell ordering.
- Extensive core tests, including `i32` extremes, checked-enumeration failures and order, full-range distance, exact line values and reversal, overflow, macro boundary and tie cases, symmetry, unique ownership, and bounded exhaustive gap/duplicate checks.
- An authoritative `MicroHexMap` in `ech_core`, with unique coordinate ownership, stable iteration, absent-coordinate lookup, minimal terrain classes, traversability, and integer fixed-point elevation.
- A deterministic `ech_core` synthetic generator for the existing radius-10, 331-tile demonstration map.
- A pure-Rust `ech_sim` crate containing stable unit and formation IDs, two provisional faction IDs, one small provisional movement profile, validated deterministic unit storage, bounded sorted authoritative occupancy stacks, and a flat authoritative OOB.
- A deterministic provisional scenario with four battalions, two regiments, one division, one Corps, one Army, one Force, one on-map Division HQ, and one on-map HQ for the independently commanded Regiment per faction.
- Contiguous canonical formation records, private dense parent/child caches, stable-ID lookup, deterministic hierarchy traversal, a UnitId-to-leaf index, and no pointer graph or Bevy types.
- A central serializable structural policy with provisional regiment, brigade, and division limits; comprehensive ID, parent, cycle, faction, unit, HQ, display-slot, and structure validation.
- A serializable independent-command capability separate from formation echelon, plus validated operational assignments with inclusive effective/expiry ticks, unique active parentage, deterministic resolution, and preserved administrative membership.
- Fifteen-minute integer travel ticks, provisional terrain/elevation entry costs, deterministic Dijkstra route planning, and stable reachable-area queries with an explicit 24-game-hour horizon.
- A Bevy 0.19 application window titled `Project Echelon`, with the development title isolated from crate and format identifiers.
- A synthetic radius-10 map containing 331 aligned flat-top micro-hex columns.
- `ech_app` conversion of authoritative integer elevation units into visual world heights, with simple plains, hills, and mountains materials.
- A reusable column mesh, ambient and directional lighting, and an angled orthographic camera that frames the map.
- A configurable operational-camera controller with camera-relative keyboard pan, wheel zoom, keyboard yaw, immediate keyboard pitch with a degree readout, middle-mouse drag, reset, bounded spatial settings, and safety clamps, including an effective floor at least 0.5 world units above the maximum synthetic terrain height.
- Height-aware mouse hover and left-click selection using a Bevy cursor ray, a bounded authoritative-map candidate corridor, and raised hex-top intersection tests.
- Lightweight blue/red provisional counters derived from authoritative OOB relationships. Enlarged Infantry Battalions place `II` high inside the upper opening of the central X; square Regiment HQs show central `HQ` and `III`; square Division HQs show central `HQ` and `XX`. A same-faction stack renders one representative counter with a shared geometric count badge and exposes its stable occupants through a client-local side tray.
- Distinct hover and selected material highlights plus development coordinate, synthetic-elevation, and selected-unit overlays.
- Presentation-only hover and deterministic sorted multi-unit selection state; click selection uses occupancy, Shift-click toggles compatible units, and drag boxes project unit positions only on release.
- Cached command and detailed OOB projections with deterministic flattened rows, viewport slicing, separate formation selection, explicit descendant-unit selection, independent HQ selection, `O` visibility control, and pointer-input consumption.
- A change-driven formation inspector, contextual order strip, and `F3` development overlay; the inspector summarizes organic, attached, detached, idle, moving, and blocked units without making presentation state authoritative.
- Presentation-only reachable-area outlines and persistent batched route layers. The selected unit shows a continuous active-plus-advisory waypoint chain, and other locally controlled active plans retain subdued active legs. Both provisional sandbox factions are locally controlled; future ownership/intelligence filtering remains a separate policy.
- Presentation-only dotted command relationships from a selected HQ or focused command formation to battalions that report through it under current effective operational parentage.
- A deterministic continuous simulation clock in `ech_sim` with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, integer-only Gregorian calendar conversion (including century leap-year rules), and a `GameState::advance_one_tick()` per-tick integration point.
- Pause/resume, five selectable speeds (1/4/12/32/96 ticks per real second), a fixed-step integer-nanosecond accumulator, a per-frame catch-up cap, retained excess time with a 2-second ceiling, and a compact top-right clock interface with keyboard and click controls.
- Clock keyboard controls (`Space`, `Minus`, `Equal`, `Digit1`–`Digit5`) and clickable `[-] [Pause/Resume] [+]` / `1 2 3 4 5` controls, with the clock panel blocking map hover and selection beneath it.
- An authoritative replace/append/clear movement-plan API in `ech_sim`, with explicit results shared by human input and future AI or per-unit group-order resolution.
- Queued coordinate waypoints with one calculated active leg, integer edge progress, revision, status, and block reason, executed over active plans in stable `UnitId` order.
- A `ContactFrictionRule` (default 8 ticks = 2 game hours) applied once per edge when origin or destination is adjacent to a hostile unit, with edge durations fixed once an edge begins.
- An incremental `ContactIndex` in `GameState` maintaining hostile adjacency with `O(log n)` lookup and underflow-safe saturating counters.
- Reachability-band overlays at 12 hours (48 ticks, cyan) and 24 hours (96 ticks, amber), rendered as thin hex-ring quads with one batched mesh per band rebuilt only on change.
- A command boundary in the `ech_app` clock chain: right-click replaces, Shift-right-click appends, and `H` clears before fixed-step advancement.
- One indexed active combat per target, compatible command joins, six-bit attack axes, active/reserve participant records, deterministic reserve promotion, provisional integer multi-axis pressure, retreat/defeat, and capacity-safe automatic advance.
- One clickable terrain-anchored marker per visible active combat, retained client-local combat details, bounded participant rows, derived progress, and batched one-arrow-per-axis presentation.
- Unit tests for authoritative map uniqueness, simulation identity and placement validation, occupancy, negative coordinates, deterministic map/scenario/unit iteration, scenario coverage, terrain/elevation movement costs, all six neighbours, occupied/invalid/unreachable route outcomes, horizon boundaries, weighted and tied route selection, route reconstruction, raised-top picking, elevated occlusion, camera pitch/yaw extremes, hover/click and occupancy-selection consistency, simulation immutability during selection/planning, travel-time formatting, unit presentation height, bidirectional world conversion, map boundaries, camera controls, highlight precedence, calendar conversion and leap-year rules, clock tick accumulation and catch-up, clock keyboard and click controls, clock-UI map-click blocking, command-result variants, movement-order execution and blocking, contact-friction application, hostile-adjacency index maintenance, reachability-band rebuild, the new speed mapping, right-click order issuance and `H` cancellation, and read-only planning queries while active orders execute.
- A successful `ech_mapgen` placeholder command with no GIS dependency.
- Reserved `assets/rules` and `assets/scenarios` directories.

## Deferred and out of scope

- Runtime OOB edit commands, operational-assignment mutation, command effects, attack movement, support attacks, frontline/offensive-line drawing, battle-plan automation, detailed combat, smooth interpolation, alternating turns, zones of control, roads/rail, weather modifiers, objectives, detailed equipment, supply, AI, economics, technology, and diplomacy.
- Naval and air systems.
- GIS ingestion, real-world map imports, and map-generation output formats.
- Physics, a separate UI framework, and third-party picking plugins.
- Imported models, textures, trees, buildings, and post-processing.
- Detailed graphics, audio, networking, multiplayer, save formats, and final public branding.

## Current limitations

- Terrain classes, elevation, and traversability are authoritative synthetic demonstration data. Meshes, materials, lighting, and world-space elevation conversion remain presentation-only.
- The displayed map is synthetic, finite, and stationary; the core coordinate and macro lattices do not yet define scenario map bounds.
- Pointer picking tests raised horizontal tile tops but not vertical column sides; a cursor over a visible side face may therefore produce no hit or select a top surface behind it.
- Units move through one queued waypoint plan per unit. Multi-selection submits stable-ID group-area intent, while hostile right-click submits an adjacent-only stable-ID attack snapshot. Compatible attacks join the target's indexed `CombatId`; participants retain immutable origins, six-direction axes, active/reserve state, and exact IDs independent of OOB membership. Four-tick integer pulses promote valid reserves and apply capped multi-axis pressure. Retreat precedes deterministic capacity-safe attacker advance. Ordinary hostile entry, attack movement, automatic rerouting, frontlines, and battle plans remain deferred.
- The 12h/24h reachability bands are informational only. Replacement and Shift-right-click append commands may target any reachable valid coordinate on the finite loaded map.
- Occupancy uses typed stack cost, load, and capacity. The provisional maximum is four same-faction stack points per micro hex; occupants are sorted by stable `UnitId`, hostile co-occupancy is forbidden, and both planning and edge completion check remaining capacity. One centred representative counter prioritises selected, primary, combat, HQ, then stable ID, with a black `load/capacity` badge on a pale backing. The tray exposes every stable occupant.
- OOB policy values and the Force/Army/Corps hierarchy are provisional scenario data. Operational assignments are resolved for command presentation but have no mutation interface, movement coupling, bonuses, or gameplay effects.
- The contact-friction penalty (default 8 ticks) and hostile-adjacency index are provisional first-pass rules reused by retreat and advance; their constants and adjacency semantics may change when zones of control are designed.
- Reachability-band outlines are presentation-only ring quads; their 12h/24h thresholds are code-owned defaults not yet scenario-configurable.
- The provisional `1935-01-01 00:00` epoch is a development default; a future scenario definition will supply the starting date and time without replacing the clock architecture.
- `ech_mapgen` reports that GIS generation is unimplemented and creates no files.
- Successful automated tests validate geometry and clock invariants but cannot replace visual inspection on every graphics driver and platform.
