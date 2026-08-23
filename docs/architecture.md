# Architecture

Project Echelon is a three-crate Cargo workspace with one-way dependency flow:

```text
ech_app ----> ech_core <---- ech_mapgen
  Bevy       pure Rust       offline tool
```

`ech_core` must not depend on Bevy or another presentation crate. The application and offline tools translate core-owned domain values at their boundaries.

## `ech_core`: authoritative domain code

`ech_core` owns deterministic, engine-independent rules and coordinates.

`MicroHexCoord` is the public project-owned axial-coordinate type. It wraps conversion to the pinned `hexx` implementation instead of making an external coordinate type the domain model. It provides construction, accessors, six neighbours in a documented stable order, distance, rings, cells within a radius, lines, and serialization traits. A micro hex has a real-world side length of 3 km; the core does not assign it a rendering-space size.

`MacroHexCoord` identifies the parent lattice for radius-4 regions containing exactly 61 micro hexes. Macro centre `(u, v)` maps to micro coordinate:

```text
(q, r) = (9u + 4v, -4u + 5v)
```

The transform has determinant 61. Parent assignment uses the exact integer inverse in cube space, Euclidean division, cube-coordinate correction, and deterministic `U`, then `V`, then `W` tie priority. It uses no floating-point arithmetic. Checked centre and region enumeration APIs return `None` when their result or complete radius-4 footprint cannot be represented by `i32` coordinates. Owned cells are returned in relative `q` ascending, then relative `r` ascending order.

Tests cover positive and negative coordinates, neighbour order, distances, line endpoints, ring and radius sizes, serialization, macro boundary cases, deterministic ties, translation and negation symmetry, overflow, unique ownership, and bounded exhaustive checks for gaps and duplicates.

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

The dedicated operational-camera plugin owns camera presentation state and a configurable settings resource. `WASD` pans in camera-relative horizontal directions, `Q`/`E` orbits around the viewed point, the mouse wheel changes orthographic scale, middle-mouse drag pans, and `Home` restores a sanitized startup view. Keyboard movement and rotation use analytically integrated local velocities for frame-rate-independent easing; accumulated wheel and pointer deltas are applied directly because Bevy has already accumulated those events for the frame. Pitch, zoom, and camera height are bounded, and zoom-aware pan speeds keep the orthographic controls comfortable.

The map-selection plugin owns a presentation-only resource containing the hovered and selected `MicroHexCoord`. After camera transforms propagate, it converts the primary-window cursor to a world ray with Bevy, intersects a fixed `y = 0` map plane, and applies the inverse flat-top layout. Project-owned cube rounding has a documented deterministic tie rule, and coordinates outside the generated radius-10 map are rejected. Hover and selection swap tile material handles, with selection taking priority; the underlying shared terrain materials are never mutated. A built-in Bevy text overlay reports the selected axial coordinate and synthetic elevation. This state does not feed into `ech_core` or become simulation state.

The ground-plane intersection is intentionally an initial presentation approximation: it does not raycast variable-height column surfaces. Nonvisual forward/inverse coordinate conversion, all generated centres, edge-adjacent points, map-boundary rejection, tile counts, camera orientation, frame-independent movement, zoom limits, reset validity, and terrain-floor invariants have unit tests.

The development-facing window title is isolated in the `product` module as `Project Echelon`. This temporary title does not affect crate names or stable data formats and can be replaced after public branding is decided.

Bevy is pinned at the workspace level to the 0.19 release and is enabled only by `ech_app`. The selected features cover the current windowed PBR renderer and its minimal built-in text UI without adding physics, a separate UI framework, GIS, or third-party picking.

## `ech_mapgen`: offline tooling

`ech_mapgen` is the boundary for future offline map-generation work. It currently prints a clear GIS-not-implemented message, includes the `ech_core` version in that message, and exits successfully. It has no GIS dependency and performs no ingestion or file generation.

## Determinism boundary

Authoritative outcomes must be reproducible from authoritative inputs in `ech_core`. Iteration and boundary tie rules that can affect outcomes require explicit ordering. Presentation may convert coordinates to floating-point world positions, choose materials, and create Bevy entities, but those values are visual only and must not feed back into simulation decisions.

The current terrain classifier is deterministic, but it belongs to `ech_app` and is synthetic presentation data rather than an authoritative terrain model.
