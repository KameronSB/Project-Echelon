# Architecture

Project Echelon is a four-crate Cargo workspace with one-way dependency flow:

```text
ech_mapgen ----> ech_core <---- ech_sim
 offline tool    pure Rust    pure Rust runtime
                    ^             ^
                    |             |
                    +--- ech_app -+
                          Bevy
```

`ech_core` and `ech_sim` must not depend on Bevy or a presentation crate. `ech_core` does not depend on `ech_sim`; the simulation builds on the core domain, while the application translates both crates' values at the presentation boundary.

## `ech_core`: authoritative domain code

`ech_core` owns deterministic, engine-independent rules, coordinates, and authoritative map state.

`MicroHexCoord` is the public project-owned axial-coordinate type. It wraps conversion to the pinned `hexx` implementation instead of making an external coordinate type the domain model. A micro hex has a real-world side length of 3 km; the core does not assign it a rendering-space size. Its total scalar `distance_to` query returns `u64`, which represents the distance across the full pairwise `i32` coordinate domain without narrowing.

APIs that can step beyond the coordinate domain are explicit about failure. `checked_neighbours` returns all six neighbours only when every result is representable, in relative `(q, r)` order `(1, 0)`, `(0, 1)`, `(-1, 1)`, `(-1, 0)`, `(0, -1)`, `(1, -1)`. `checked_ring` and `checked_within_radius` return `None` unless every coordinate and the exact iterator count fit; they never return a partial region. Radius-zero rings contain the centre, positive rings begin at relative `(radius, 0)` and follow the same cyclic direction order, and radius enumeration is ordered by relative `q` ascending and then relative `r` ascending.

`line_to` includes both endpoints and uses `i128` rational interpolation in cube `Q`, `R`, and `S` coordinates, so it does not depend on floating-point behavior. Each scalar rational is rounded to nearest with ties to even. If the independently rounded components violate `Q + R + S = 0`, the component with the greatest residual is corrected, with deterministic `Q`, then `R`, then `S` priority on equal residuals. The resulting path is stable for adjacent cells, extreme endpoints, and reversed endpoints.

`MacroHexCoord` identifies the parent lattice for radius-4 regions containing exactly 61 micro hexes. Macro centre `(u, v)` maps to micro coordinate:

```text
(q, r) = (9u + 4v, -4u + 5v)
```

The transform has determinant 61. Parent assignment uses the exact integer inverse in cube space, Euclidean division, cube-coordinate correction, and deterministic `U`, then `V`, then `W` priority when correction errors tie. It uses no floating-point arithmetic. Checked centre and region enumeration APIs return `None` when their result or complete radius-4 footprint cannot be represented by `i32` coordinates. Owned cells are returned in relative `q` ascending, then relative `r` ascending order.

Core tests cover positive, negative, and `i32`-extreme coordinates; the full `u64` distance range; checked neighbour, ring, and radius failures and ordering; exact line values, adjacency, reversal, and rounding ties; serialization; macro boundary cases and `U`/`V`/`W` tie priority; translation and negation symmetry; overflow; unique ownership; and bounded exhaustive checks for gaps and duplicates.

`MicroHexMap` owns the authoritative tile set. It uses a coordinate-keyed `BTreeMap`, so a coordinate can have at most one `MicroHexTile`, absence is an explicit `None` lookup result, and iteration is stable ascending `(q, r)`. A tile stores its project-owned coordinate, minimal `TerrainClass` (`Plains`, `Hills`, or `Mountains`), `Elevation`, and traversability. `Elevation` is an `i32` fixed-point value measured in hundredths of an elevation unit, not a floating-point rendering height. This keeps authoritative values exact and reproducible across platforms.

The current `generate_synthetic_map` function also belongs to `ech_core`: it produces the authoritative finite radius-10 demonstration map deterministically from `SyntheticMapConfig`, without a seed, Bevy type, GIS input, or file output. It intentionally remains a compact demonstration generator rather than a final terrain taxonomy or map-import pipeline.

## `ech_sim`: authoritative runtime state

`ech_sim` owns authoritative runtime game and unit state. It is pure Rust, depends on `ech_core`, and contains no Bevy types. `UnitId` is a stable ordered numeric identity rather than a Bevy `Entity` or collection index: an ECS entity is presentation-lifetime state and may change when entities are respawned, while an authoritative identifier must remain deterministic and suitable for later commands, logs, replays, and save data.

The minimal `Unit` contains only its `UnitId`, provisional `FactionId`, technical label, current `MicroHexCoord`, and `MovementProfile`. The Prompt 10 maximum/remaining movement-point pair was removed because a replenishing allowance implied turn resets. The single current `ProvisionalGround` profile describes travel cost without adding a unit-class taxonomy. Units deliberately have no combat, supply, hierarchy, equipment, or other detailed military attributes.

`GameState` owns the authoritative map and units. Units are stored by `UnitId` in a `BTreeMap`, producing unambiguous lookup and stable ascending iteration. A second ordered coordinate index supports occupancy lookup and enforces the current temporary one-unit-per-micro-hex stacking rule. Insertion rejects duplicate IDs, absent coordinates, untraversable tiles, and occupied coordinates with explicit errors. The map is immutable through the public runtime API, so an accepted placement cannot later lose its referenced tile.

The deterministic provisional scenario builder is separate from `GameState` storage and validation. It creates factions `A` and `B`, three technically labelled units for each, and unique valid placements on the radius-10 synthetic map. This constructor can later be replaced by scenario loading without rewriting the runtime model.

### Deterministic movement planning

Movement duration is represented by the integer `TravelTicks` newtype. One provisional simulation tick is 15 in-game minutes, so the demonstration's explicit 96-tick planning horizon represents 24 game hours. Authoritative calculations never use floating-point seconds, wall-clock time, frame delta, or Bevy `Time`; the representation is therefore compatible with a later deterministic fixed-step clock without introducing that clock now.

The provisional destination-entry costs are:

| Destination terrain | Travel ticks | Game duration |
|---|---:|---:|
| Plains | 6 | 1 hour 30 minutes |
| Hills | 9 | 2 hours 15 minutes |
| Mountains | 15 | 3 hours 45 minutes |

Uphill travel adds one tick for every started 100 authoritative fixed-point elevation units. Level and downhill travel have no additional elevation charge. This is integer ceiling division over `Elevation::units()`; no slope or world-space floating point enters simulation logic.

`ech_sim` runs bounded Dijkstra queries directly over `GameState`, because terrain costs, traversability, occupancy, and route choice are authoritative rules rather than rendering concerns. It supports one-destination routes and stable ascending-coordinate reachable-area results. The selected unit's starting coordinate is always included at zero ticks. Missing and untraversable destinations are invalid, occupied destinations are blocked, and valid but disconnected or over-horizon destinations are unreachable. Both friendly and enemy occupants block entry under the current one-unit-per-hex rule.

The frontier is ordered first by total `TravelTicks`, then ascending `MicroHexCoord`. When two arrivals have equal duration, the lower immediate predecessor coordinate is retained. These rules, ordered maps, and stable neighbour sorting make identical inputs produce identical arrivals and reconstructed routes without relying on hash iteration.

Planning is read-only: reaching a coordinate in a query neither moves a unit, reserves a route, nor creates an order. A planning horizon is not a turn allowance, and Project Echelon is not introducing alternating turns. Movement execution and a pausable continuous-time fixed-step clock remain later milestones.

## `ech_app`: Bevy presentation

`ech_app` owns rendering, cameras, lighting, window integration, and input presentation. A single Bevy resource wraps the authoritative `ech_sim::GameState`; terrain rendering reads its core-owned map, and unit presentation reads its simulation-owned units. Rendering components and Bevy types remain inside this crate.

The current startup scene:

- Receives the authoritative radius-10 map containing 331 micro hexes from `ech_core`.
- Treats one micro-hex side as 1.0 Bevy world unit.
- Converts flat-top axial `(q, r)` to the horizontal XZ plane using `x = 1.5q` and `z = sqrt(3) * (r + q/2)`.
- Reuses one custom flat-top hexagonal-column mesh for every tile.
- Converts each authoritative fixed-point elevation to a Bevy `f32` world height only while constructing its column entity, then represents the three terrain classes with shared materials.
- Creates one lightweight cuboid marker for each authoritative unit. Its component stores only `UnitId`; marker transform and faction material are derived from `GameState`, so Bevy entities never become authoritative unit state.
- Positions each marker above the tile's converted authoritative elevation, colors provisional faction A blue and faction B red, and uses a yellow presentation-only selected material.
- Requests a 96-tick reachable-area query for the selected unit and route queries when the hovered destination changes. Green reachable, purple route, red-orange unavailable-hover, gold hover, cyan selected-hex, and yellow selected-unit materials remain presentation-only.
- Uses global ambient light, one directional light, and an angled orthographic camera initially sized to frame the map.
- Disables tonemapping for this minimal scene so no color-grading LUT asset is required.

The dedicated operational-camera plugin owns camera presentation state, its upper-right pitch readout, and a configurable settings resource. `WASD` pans in camera-relative horizontal directions, `Q`/`E` orbits around the viewed point, `R` immediately makes the view steeper, `F` immediately makes it shallower, the mouse wheel changes orthographic scale, middle-mouse drag pans, and `Home` restores a sanitized startup view. Keyboard movement and yaw use analytically integrated local velocities for frame-rate-independent easing; pitch directly integrates configured angular speed over frame time so even short input is visible without sacrificing frame-rate independence. Accumulated wheel and pointer deltas are applied directly because Bevy has already accumulated those events for the frame. Pitch is measured above the horizontal map plane, displayed in degrees, and clamped from 25 to 75 degrees; the text is replaced only when its displayed whole-degree value changes. Zoom and camera height are also bounded, and zoom-aware pan speeds keep the orthographic controls comfortable. The effective minimum camera height is the greater of the sanitized configured floor and `MAX_SYNTHETIC_TERRAIN_HEIGHT + 0.5`; with the current 2.2-unit maximum terrain this is at least 2.7 world units. Finite spatial settings are clamped to a conservative 100,000-world-unit magnitude, and the generated transform is validated with a known-valid default fallback, preventing even extreme configuration values from producing a non-finite camera.

The map-selection plugin owns a presentation-only resource containing the hovered and selected `MicroHexCoord` plus an optional selected `UnitId`. After camera transforms propagate, it asks Bevy to construct the primary-window cursor ray and passes that world-space ray to the app-owned height-aware picker. Hover updates first and click selection is chained immediately afterward, so a click always consumes the same result displayed as hovered. The selected unit is resolved by one `GameState::occupant_at` lookup on that picked coordinate: occupied hexes select their unit, empty valid hexes clear unit selection, and no-hit hover changes do not mutate authoritative state. Built-in Bevy text overlays report the selected coordinate/elevation and the selected unit's technical label, faction, and coordinate.

The movement-presentation plugin caches pure-Rust query results but does not store authoritative movement state. It recomputes the reachable area only when the selected unit or explicit horizon changes, and recomputes the route only when those inputs or the hovered coordinate change. One material compositor applies deterministic visual precedence—selected hex, unavailable hover, normal hover, route, reachable area, base terrain—so presentation systems do not compete over terrain handles. Routes reuse existing tile entities rather than creating a persistent entity for every possible path edge. The overlay formats ticks as game hours/minutes without changing the authoritative value.

The height-aware picker first clips the downward ray to the minimum and maximum authoritative tile-top heights. It projects that finite segment into fractional axial coordinates, adds a one-cell footprint margin, clips the rectangle to cached authoritative map bounds, and rejects any corridor wider than 12 coordinates on either axis. It then performs coordinate lookups only inside that corridor, ignores absent coordinates, intersects each present tile's horizontal top plane, and checks the hit point against the exact flat-top hex footprint. The nearest positive intersection wins; an exact distance tie uses ascending `(q, r)` coordinate order. Runtime work is `O(C)` for `C` corridor coordinates, with `C <= 144`, independent of total map tile count. The current camera's 25-degree minimum pitch and 1.85-world-unit terrain-height range normally produce a much smaller corridor. This avoids a physics engine, colliders, a picking plugin, and a full per-frame scan or raycast of all 331 tiles.

Nonvisual tests cover raised-top picking, elevated-tile occlusion, nearest-hit ordering, negative and absent coordinates, no-hit behavior, deterministic edge ties, camera pitch/yaw extremes, cursor-ray/map-space agreement, hover/click consistency, authoritative occupancy selection, empty-hex clearing, immutable simulation state during selection/planning, all six movement neighbours, terrain and integer elevation costs, friendly/enemy occupancy blocking, horizon inclusion, weighted-route choice, stable route ties and reconstruction, travel-time formatting, highlight precedence, forward/inverse coordinate conversion, map boundaries, camera controls, terrain values, and presentation conversion of authoritative elevation for terrain and unit markers.

The development-facing window title is isolated in the `product` module as `Project Echelon`. This temporary title does not affect crate names or stable data formats and can be replaced after public branding is decided.

Bevy is pinned at the workspace level to the 0.19 release and is enabled only by `ech_app`. The selected features cover the current windowed PBR renderer and its minimal built-in text UI without adding physics, a separate UI framework, GIS, or third-party picking.

## `ech_mapgen`: offline tooling

`ech_mapgen` is the boundary for future offline map-generation work. It currently prints a clear GIS-not-implemented message, includes the `ech_core` version in that message, and exits successfully. It has no GIS dependency and performs no ingestion or file generation.

## Determinism boundary

Authoritative outcomes must be reproducible from authoritative inputs in `ech_core` and `ech_sim`. Iteration and boundary tie rules that can affect outcomes require explicit ordering. Presentation may convert coordinates to floating-point world positions, choose materials, create Bevy entities, and remember current UI selection, but those values are visual only and must not feed back into simulation decisions.

The current terrain generator and its tile values are deterministic authoritative demonstration data in `ech_core`. Runtime units, occupancy, placement validation, travel ticks, movement costs, reachable areas, and route selection are authoritative in `ech_sim`. Material colors, mesh geometry, world-height conversion, height-aware ray construction/intersection, lighting, reachable/route highlights, formatted duration text, selected highlights, and entity layout remain presentation concerns in `ech_app`.

Movement execution, a running fixed-step clock, pause/speed controls, movement orders, zones of control, roads/rail, weather, combat, objectives, supply, AI, networking, save files, and detailed unit attributes are deliberately deferred.
