# Architecture

Project Echelon is a three-crate Cargo workspace with one-way dependency flow:

```text
ech_app ----> ech_core <---- ech_mapgen
  Bevy       pure Rust       offline tool
```

`ech_core` must not depend on Bevy or another presentation crate. The application and offline tools translate core-owned domain values at their boundaries.

## `ech_core`: authoritative domain code

`ech_core` owns deterministic, engine-independent rules and coordinates.

`MicroHexCoord` is the public project-owned axial-coordinate type. It wraps conversion to the pinned `hexx` implementation instead of making an external coordinate type the domain model. A micro hex has a real-world side length of 3 km; the core does not assign it a rendering-space size. Its total scalar `distance_to` query returns `u64`, which represents the distance across the full pairwise `i32` coordinate domain without narrowing.

APIs that can step beyond the coordinate domain are explicit about failure. `checked_neighbours` returns all six neighbours only when every result is representable, in relative `(q, r)` order `(1, 0)`, `(0, 1)`, `(-1, 1)`, `(-1, 0)`, `(0, -1)`, `(1, -1)`. `checked_ring` and `checked_within_radius` return `None` unless every coordinate and the exact iterator count fit; they never return a partial region. Radius-zero rings contain the centre, positive rings begin at relative `(radius, 0)` and follow the same cyclic direction order, and radius enumeration is ordered by relative `q` ascending and then relative `r` ascending.

`line_to` includes both endpoints and uses `i128` rational interpolation in cube `Q`, `R`, and `S` coordinates, so it does not depend on floating-point behavior. Each scalar rational is rounded to nearest with ties to even. If the independently rounded components violate `Q + R + S = 0`, the component with the greatest residual is corrected, with deterministic `Q`, then `R`, then `S` priority on equal residuals. The resulting path is stable for adjacent cells, extreme endpoints, and reversed endpoints.

`MacroHexCoord` identifies the parent lattice for radius-4 regions containing exactly 61 micro hexes. Macro centre `(u, v)` maps to micro coordinate:

```text
(q, r) = (9u + 4v, -4u + 5v)
```

The transform has determinant 61. Parent assignment uses the exact integer inverse in cube space, Euclidean division, cube-coordinate correction, and deterministic `U`, then `V`, then `W` priority when correction errors tie. It uses no floating-point arithmetic. Checked centre and region enumeration APIs return `None` when their result or complete radius-4 footprint cannot be represented by `i32` coordinates. Owned cells are returned in relative `q` ascending, then relative `r` ascending order.

Core tests cover positive, negative, and `i32`-extreme coordinates; the full `u64` distance range; checked neighbour, ring, and radius failures and ordering; exact line values, adjacency, reversal, and rounding ties; serialization; macro boundary cases and `U`/`V`/`W` tie priority; translation and negation symmetry; overflow; unique ownership; and bounded exhaustive checks for gaps and duplicates.

## `ech_app`: Bevy presentation

`ech_app` owns rendering, cameras, lighting, window integration, and input presentation. It consumes `MicroHexCoord` values from `ech_core`; rendering components and Bevy types remain inside this crate.

The current startup scene:

- Enumerates a radius-10 grid containing 331 micro hexes.
- Treats one micro-hex side as 1.0 Bevy world unit.
- Converts flat-top axial `(q, r)` to the horizontal XZ plane using `x = 1.5q` and `z = sqrt(3) * (r + q/2)`.
- Reuses one custom flat-top hexagonal-column mesh for every tile.
- Selects deterministic synthetic plains, hills, and mountains from the coordinates and represents them with three shared materials and three fixed column heights.
- Uses global ambient light, one directional light, and an angled orthographic camera initially sized to frame the map.
- Disables tonemapping for this minimal scene so no color-grading LUT asset is required.

The dedicated operational-camera plugin owns camera presentation state, its upper-right pitch readout, and a configurable settings resource. `WASD` pans in camera-relative horizontal directions, `Q`/`E` orbits around the viewed point, `R` immediately makes the view steeper, `F` immediately makes it shallower, the mouse wheel changes orthographic scale, middle-mouse drag pans, and `Home` restores a sanitized startup view. Keyboard movement and yaw use analytically integrated local velocities for frame-rate-independent easing; pitch directly integrates configured angular speed over frame time so even short input is visible without sacrificing frame-rate independence. Accumulated wheel and pointer deltas are applied directly because Bevy has already accumulated those events for the frame. Pitch is measured above the horizontal map plane, displayed in degrees, and clamped from 25 to 75 degrees; the text is replaced only when its displayed whole-degree value changes. Zoom and camera height are also bounded, and zoom-aware pan speeds keep the orthographic controls comfortable. The effective minimum camera height is the greater of the sanitized configured floor and `MAX_SYNTHETIC_TERRAIN_HEIGHT + 0.5`; with the current 2.2-unit maximum terrain this is at least 2.7 world units. Finite spatial settings are clamped to a conservative 100,000-world-unit magnitude, and the generated transform is validated with a known-valid default fallback, preventing even extreme configuration values from producing a non-finite camera.

The map-selection plugin owns a presentation-only resource containing the hovered and selected `MicroHexCoord`. After camera transforms propagate, it converts the primary-window cursor to a world ray with Bevy, intersects a fixed `y = 0` map plane, and applies the inverse flat-top layout. Project-owned cube rounding has a documented deterministic tie rule, and coordinates outside the generated radius-10 map are rejected. Hover and selection swap tile material handles, with selection taking priority; the underlying shared terrain materials are never mutated. Selection is mutably accessed only when a primary-button click changes the selected coordinate, so idle and redundant-click frames do not trigger material or selection-readout work. A built-in Bevy text overlay reports the selected axial coordinate and synthetic elevation. This state does not feed into `ech_core` or become simulation state.

The ground-plane intersection is intentionally an initial presentation approximation: it does not raycast variable-height column surfaces. Nonvisual tests cover forward/inverse coordinate conversion, all generated centres, edge-adjacent points, map-boundary rejection, tile counts, camera orientation, frame-independent movement and pitch, simultaneous pan-and-rotation trajectories at different frame rates, zoom limits, reset validity, low configured camera floors, extreme spatial settings, concrete expected terrain classifications and heights, and a headless camera-system path from `R`/`F`/`Home` input through controller state, camera transform, and the pitch readout. Headless selection tests cover hover-to-click transitions, persistence while hover moves, clearing on an outside click, selected-material precedence over hover, restoration of the base material when neither state applies, and idle/no-op click change detection.

The development-facing window title is isolated in the `product` module as `Project Echelon`. This temporary title does not affect crate names or stable data formats and can be replaced after public branding is decided.

Bevy is pinned at the workspace level to the 0.19 release and is enabled only by `ech_app`. The selected features cover the current windowed PBR renderer and its minimal built-in text UI without adding physics, a separate UI framework, GIS, or third-party picking.

## `ech_mapgen`: offline tooling

`ech_mapgen` is the boundary for future offline map-generation work. It currently prints a clear GIS-not-implemented message, includes the `ech_core` version in that message, and exits successfully. It has no GIS dependency and performs no ingestion or file generation.

## Determinism boundary

Authoritative outcomes must be reproducible from authoritative inputs in `ech_core`. Iteration and boundary tie rules that can affect outcomes require explicit ordering. Presentation may convert coordinates to floating-point world positions, choose materials, and create Bevy entities, but those values are visual only and must not feed back into simulation decisions.

The current terrain classifier is deterministic, but it belongs to `ech_app` and is synthetic presentation data rather than an authoritative terrain model.
