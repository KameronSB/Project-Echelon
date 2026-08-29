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

The minimal `Unit` contains only its `UnitId`, provisional `FactionId`, technical label, current `MicroHexCoord`, and `MovementProfile`. An earlier provisional maximum/remaining movement-point pair was removed because a replenishing allowance implied turn resets. The single current `ProvisionalGround` profile describes travel cost without adding a unit-class taxonomy. Units deliberately have no combat, supply, hierarchy, equipment, or other detailed military attributes.

`GameState` owns the authoritative map, units, and the deterministic `SimClock`. Units are stored by `UnitId` in a `BTreeMap`, producing unambiguous lookup and stable ascending iteration. A second ordered coordinate index maps each occupied hex to a sorted `Vec<UnitId>`. The provisional capacity is four same-faction units: hostile co-occupancy and excess capacity are rejected explicitly. The collection is authoritative and never depends on Bevy entity order. The map is immutable through the public runtime API, so an accepted placement cannot later lose its referenced tile.

The deterministic provisional scenario builder is separate from `GameState` storage and validation. It creates factions `A` and `B`, four technically labelled battalions, one Division HQ, and one Regiment HQ for each, with unique valid placements on the radius-10 synthetic map. The Regiment HQ commands the independently commandable Regiment that reports operationally to Corps. This constructor can later be replaced by scenario loading without rewriting the runtime model.

### Flat authoritative Order of Battle

The OOB is logically hierarchical but physically flat. `OrderOfBattleDefinition` is the serializable boundary and contains stable `FormationRecord` values, a strongly typed `OobStructuralPolicy`, and `OperationalAssignment` records. Construction sorts records by `FormationId`, validates the whole definition, and builds private dense caches: a stable-ID-to-index `BTreeMap`, a parent-index vector, compressed child offsets and indices, deterministic root indices, a `UnitId`-to-battalion-leaf index, and compact per-assignee operational-assignment spans. Ordinary traversal follows dense integer indices through contiguous vectors after the initial stable-ID resolution. Dense indices are never returned as persistent identity, serialized, placed in commands, or sent across a future network boundary.

This layout avoids boxed recursive nodes, raw pointers, per-node heap ownership, and address-dependent behavior. The same definition always produces the same dense layout, roots, child order, and descendant `UnitId` results. Children are ordered by the HOI-style `display_slot` and then `FormationId`; the slot is presentation metadata and never a second source of parent-child truth. Each record has only one optional administrative parent, which remains the canonical hierarchy relationship.

`FormationId` is a stable ordered serializable `u32` newtype distinct from `UnitId`. Supported provisional kinds are Force, Army Group, Army, Army Corps, Division, Brigade, Regiment, BattalionFormation, and AdHocGroup. `Force` is the scenario root. A `BattalionFormation` is a leaf that references one authoritative on-map `UnitId`; it contains no duplicate position, movement, combat, or occupancy state.

Validation rejects duplicate formation IDs, missing parents, self-parenting, direct and indirect cycles, cross-faction parenting, duplicate sibling display slots within a faction/parent, missing or duplicate battalion unit references, unknown or cross-faction units, and invalid or cross-faction HQ references. Cycle validation is linear in formation count. The provisional structural policy requires 2–6 battalion leaves per regiment and 2–6 regiments per brigade, permits at most six direct regiment/brigade manoeuvre formations per division, and can allow or forbid mixed direct regiment/brigade layouts. These are replaceable scenario rules, not universal historical claims, and their errors identify the violated rule.

`FormationCapabilities::independently_commandable` is authoritative and separate from `FormationKind`: Division, Brigade, Regiment, and Battalion formations can be independently tasked without inventing a new echelon. The provisional administrative hierarchy is `Force -> Army -> Army Corps -> Division -> Regiment -> BattalionFormation`. `ArmyGroup` remains a supported kind that can later be inserted between Force and Army without changing physical storage.

Administrative and operational command are separate. Administrative parentage is stable scenario organization. `OperationalAssignment` identifies an assignee and valid operational parent plus inclusive effective tick, optional inclusive expiry tick, and deterministic sequence. Both independent tasking and non-independent attachments use this relationship without rewriting administrative parentage. Overlapping intervals, cross-faction edges, invalid command parents, and effective operational cycles are rejected. Runtime reassignment commands remain deferred.

Organisational formations do not imply map presence. Every formation may reference an optional HQ `UnitId`; an independently tasked formation may nominate a stable `command_host` where policy permits it. The explicit requirement is `None`, `OwnHeadquarters`, or `OwnOrCommandHost`: Divisions, independently commandable Brigades, and independently commandable Regiments reporting directly to Corps or higher require their own HQ; independently tasked Battalions and future ad hoc groups may use a valid same-faction host; organic Regiments and non-independent attached specialist Battalions need no HQ. The provisional direct-to-Corps Regiments own stable HQ units rather than borrowing their Division HQs. Only authoritative `Unit` records participate in occupancy and movement. Command range, bonuses, staff, radio, leader, combat, and supply effects are absent.

The provisional hierarchy for each faction is one Force, Army, Corps, and Division, two Regiments, two battalion leaves per regiment, one separate on-map Division HQ, and one on-map HQ for the independently tasked Regiment. Command-host support remains available for future temporary Battalion and ad hoc relationships without destructively changing administrative parentage.

### Deterministic movement planning

Movement duration is represented by the integer `TravelTicks` newtype. One provisional simulation tick is 15 in-game minutes. The 48- and 96-tick thresholds are informational reachability bands, not order limits: replacement, append, preview, and advisory route calculation use an unbounded search horizon over the finite loaded map. Authoritative calculations never use floating-point seconds, wall-clock time, frame delta, or Bevy `Time`.

The provisional destination-entry costs are:

| Destination terrain | Travel ticks | Game duration |
|---|---:|---:|
| Plains | 6 | 1 hour 30 minutes |
| Hills | 9 | 2 hours 15 minutes |
| Mountains | 15 | 3 hours 45 minutes |

Uphill travel adds one tick for every started 100 authoritative fixed-point elevation units. Level and downhill travel have no additional elevation charge. This is integer ceiling division over `Elevation::units()`; no slope or world-space floating point enters simulation logic.

`ech_sim` runs bounded Dijkstra queries directly over `GameState`, because terrain costs, traversability, occupancy capacity, and route choice are authoritative rules rather than rendering concerns. It supports one-destination routes and stable ascending-coordinate reachable-area results. The selected unit's starting coordinate is always included at zero ticks. Missing and untraversable destinations are invalid; hostile or full destinations are blocked; friendly stacks below capacity are traversable; and valid but disconnected or over-horizon destinations are unreachable.

The frontier is ordered first by total `TravelTicks`, then ascending `MicroHexCoord`. When two arrivals have equal duration, the lower immediate predecessor coordinate is retained. These rules, ordered maps, and stable neighbour sorting make identical inputs produce identical arrivals and reconstructed routes without relying on hash iteration.

Planning is read-only: reaching a coordinate in a query neither moves a unit nor reserves a route. Informational reachability bands are not a turn allowance or click restriction, and Project Echelon is not introducing alternating turns. Authoritative movement orders and their per-tick execution are described below.

### Deterministic simulation clock

Authoritative simulation time lives in `ech_sim::clock`. It is pure Rust, stores only integer ticks, and never depends on Bevy `Time`, frame delta, wall-clock time, or floating-point seconds. `SimTick(u64)` is the absolute elapsed-tick count; `TravelTicks` remains the separate relative-duration type for movement. `MINUTES_PER_SIMULATION_TICK` (15) is the single canonical tick definition, shared by the clock and by movement planning so that calendar time and route estimates always agree.

`SimClock` holds the elapsed `SimTick` plus a `SimEpoch`. The provisional epoch is `1935-01-01 00:00`, exposed as a default rather than embedded into the architecture, so a future scenario definition can supply its own starting date and time via `SimEpoch::new` and `GameState::new_at_epoch` without replacing the clock. Calendar conversion is derived on demand with integer-only Gregorian arithmetic (Howard Hinnant's `days_from_civil`/`civil_from_days`), correctly handling month and year boundaries, the four/one-hundred/four-hundred leap-year rules, and a two-digit 24-hour `hh:mm` representation. It is never stored, so authoritative time stays exact and reproducible across platforms.

`GameState::advance_one_tick()` advances the clock by exactly one tick and is the stable per-tick integration point. It also processes active movement orders (see below). No combat or AI logic executes yet. Later per-tick systems will be invoked from this single boundary rather than from presentation code.

### Authoritative movement plans and execution

`ech_sim` exposes one authoritative command API used by human input and future AI or group-order coordinators. `ReplaceMovementPlan`, `AppendMovementWaypoint`, and `ClearMovementPlan` carry only stable `UnitId` values and authoritative `MicroHexCoord` destinations. Explicit results distinguish unknown units, invalid waypoints, absent or untraversable tiles, friendly and enemy occupancy, and unreachable destinations. A future host can authority-check, sequence, reject, and replay these commands without transmitting Bevy entities, dense indices, pointers, transforms, or generated meshes.

An accepted plan is keyed by `UnitId` and contains a `VecDeque` of minimal coordinate waypoints, at most one calculated active route leg, integer edge progress, issue tick, monotonic revision, status, and optional block reason. Replacement discards partial edge progress and replans from the current authoritative hex; no between-hex state exists. Appending validates intent after the queue tail but stores no enormous multi-waypoint route. Clearing retains a terminal cancelled plan with an empty queue and leaves the coordinate unchanged.

`GameState::advance_one_tick()` processes only active plans in ascending `UnitId` order. A unit remains in its origin until an integer edge duration completes, then its stable ID moves atomically between sorted occupancy stacks and the hostile-contact indexes update. A newly full or hostile destination blocks the edge without overlap. Reaching a waypoint pops it and calculates the next leg once. An invalid later waypoint preserves remaining intent in `Blocked` state and requires replacement or clearing; pathfinding is not retried every tick. The shared edge-cost boundary can later accept deterministic roads, weather, supply, fuel, and command-delay modifiers without changing waypoint storage.

Occupancy is rechecked at edge completion. If the next hex is occupied when an edge finishes, the order becomes `Blocked` and is retried each subsequent tick until the hex clears; the unit does not teleport, swap, or overlap an occupant, keeping execution deterministic under contention.

The `ContactFrictionRule` adds a configurable contact penalty (default 8 ticks, i.e. 2 game hours) to an edge's duration when either the origin or the destination of that edge is adjacent to a hostile unit. The penalty is applied once per edge, and an edge's duration is fixed once the edge begins; later edges in the same order recompute contact against the unit's updated position.

Hostile adjacency is served by `ContactIndex`, held in `GameState` and maintained incrementally on unit insert and move. `has_hostile_adjacent(faction, coord)` is an `O(log n)` lookup that never scans all units, and the index uses underflow-safe saturating counters so a misplaced decrement cannot corrupt adjacency state.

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
- Requests a 96-tick reachable-area query for the selected unit and route queries when the hovered destination changes. Reachability bands are batched thin hex-ring meshes. Route layers are created lazily only for validated non-empty indexed geometry, then retain stable mesh handles and update assets in place; an empty layer is hidden without assigning an empty mesh or removing a referenced asset. The selected plan combines its stored authoritative active leg with cached sequential advisory legs for later waypoints. Advisory cache keys include plan, coordinate, occupancy/contact, immutable-map, and movement-rule revisions. Geometry uses the maximum current/preceding/following tile-top height plus clearance, trims the origin outside the counter footprint, shares mitered join vertices, and places markers above the ribbon.
- Uses global ambient light, one directional light, and an angled orthographic camera initially sized to frame the map.
- Disables tonemapping for this minimal scene so no color-grading LUT asset is required.

The dedicated operational-camera plugin owns camera presentation state, its upper-right pitch readout, and a configurable settings resource. `WASD` pans in camera-relative horizontal directions, `Q`/`E` orbits around the viewed point, `R` immediately makes the view steeper, `F` immediately makes it shallower, the mouse wheel changes orthographic scale, middle-mouse drag pans, and `Home` restores a sanitized startup view. Keyboard movement and yaw use analytically integrated local velocities for frame-rate-independent easing; pitch directly integrates configured angular speed over frame time so even short input is visible without sacrificing frame-rate independence. Accumulated wheel and pointer deltas are applied directly because Bevy has already accumulated those events for the frame. Pitch is measured above the horizontal map plane, displayed in degrees, and clamped from 25 to 75 degrees; the text is replaced only when its displayed whole-degree value changes. Zoom and camera height are also bounded, and zoom-aware pan speeds keep the orthographic controls comfortable. The effective minimum camera height is the greater of the sanitized configured floor and `MAX_SYNTHETIC_TERRAIN_HEIGHT + 0.5`; with the current 2.2-unit maximum terrain this is at least 2.7 world units. Finite spatial settings are clamped to a conservative 100,000-world-unit magnitude, and the generated transform is validated with a known-valid default fallback, preventing even extreme configuration values from producing a non-finite camera.

The map-selection plugin owns presentation-only hovered/selected coordinates and a `UnitSelection`. Selected IDs are kept in a sorted vector with an optional primary ID and faction. Replace, add, remove, toggle, clear, and bulk-selection operations preserve stable iteration and prevent opposing factions from coexisting. The most recently explicitly added unit becomes primary; removal falls back deterministically. This state is client-local and is excluded from authoritative equality, commands, hashes, snapshots, and future replication.

After camera transforms propagate, the plugin constructs the primary-window cursor ray and passes it to the app-owned height-aware picker. A normal left-click resolves one `GameState::occupant_at` lookup; Shift-click toggles a compatible unit. Pointer travel beyond a small threshold becomes a drag box, applied only on button release. The release pass projects current on-map unit positions and checks only then which counters fall inside the rectangle, making selection `O(visible spatial units)` per completed drag rather than a per-frame full scan. Replacement box selection deterministically chooses one faction from sorted candidates; additive selection accepts only the current faction. Empty ordinary clicks clear units, while selection queries never mutate `GameState`.

The OOB browser has two cached projections. Command mode follows effective operational parents and normally shows Force, Army, Corps, Division, and independently commandable subordinates; detailed mode follows administrative parentage and exposes organic Regiment and Battalion rows through expansion. Expansion, mode, visibility, integer row scroll position, selected `FormationId`, and cached viewport rows are client-local. A single text presentation displays only the current slice and rebuilds only for relevant OOB, operational-boundary, selection, expansion, visibility, mode, or scroll changes. Ordinary row clicks select a formation and open its inspector without changing unit selection. Descendant units are selected only through an explicit order-strip action, while `[HQ]` selects the HQ independently.

The lower-left formation inspector uses a presentation-only summary cache. It records its relevant stable unit IDs, then rebuilds only when the selected formation, OOB/operational revision, or one of those unit/HQ states changes. Organic descendant membership comes from administrative hierarchy; attached and detached groups are derived from active operational assignments. Waiting/Moving orders count as moving, Blocked counts separately, and terminal or absent orders count as idle. Future combat, strength, and supply presentation can add invalidation reasons without replacing the authoritative OOB.

Clock, OOB, inspector, and contextual order-strip regions consume pointer input before map selection or movement-order issuance. OOB scrolling is also excluded from camera zoom. `O` toggles the browser and `F3` toggles optional development diagnostics. Multi-selection has no movement subject: reachability and route presentation are disabled, right-click and the disabled group control queue no command, and the order strip reports that group movement is unavailable. Existing single-unit movement and halt continue through the same authoritative `GameCommand` boundary.

The movement-presentation plugin caches pure-Rust query results but stores no authoritative movement state. A small stable set of batched layers covers preview, selected active/queued/marker/blocked geometry, selected-formation routes, and subdued local routes; it never creates an entity per segment. `AllLocallyControlledActiveOrders` is the provisional client-local visibility policy: the selected unit shows its full chain, selected-formation units may receive medium emphasis, and other locally controlled active orders retain subdued active legs after deselection. Both factions are locally controlled in the current sandbox. `SelectedOnly` and `SelectedFormation` remain supported policy boundaries, and future ownership/intelligence inputs can hide unauthorized plans without changing authoritative orders.

Counter presentation also remains client-local. Role and echelon are derived from authoritative unit-to-formation and HQ-to-commanded-formation indexes rather than duplicated mutable fields. Enlarged infantry counters place Battalion `II` high inside the upper opening of the central X. Square Regiment and Division HQ counters retain separate `III` and `XX` command-echelon regions and a correctly oriented geometric `HQ`. A stack renders only its deterministic highest stable-ID representative at the hex centre with a shared geometric 2–4 badge. Selecting that coordinate opens one cached screen-space tray beside the projected counter; its stable rows expose every occupant for explicit individual selection without creating additional physical map counters or duplicating membership state.

Selecting an HQ unit, or focusing a formation with an HQ, creates a single stable batched dotted-line layer to current reporting battalions. Membership follows effective operational parents at the authoritative simulation tick, so the independent Regiment's battalions link to its Regiment HQ rather than the Division HQ. Geometry is client-local, terrain-clear, trimmed outside both counter footprints, rebuilt only when its stable-ID/coordinate stamp changes, and hidden without replacing its mesh with empty geometry.

The clock plugin owns only execution-control state and presentation; authoritative time stays in `ech_sim`. Its `ClockControl` resource starts paused at Speed 1 and holds the selected `SpeedLevel` and an integer-nanosecond real-time accumulator. Pause state and selected speed are application controls and never replace the authoritative elapsed tick. Each frame a pure fixed-step function converts the frame delta into a whole number of ticks: it adds delta nanoseconds to the accumulator, consumes whole ticks up to a per-frame cap (`MAX_TICKS_PER_FRAME = 96`), retains the fractional remainder, and clamps the accumulator to a 2-second ceiling to prevent a permanent spiral at high speed. The driver then calls `SimulationResource::advance_one_tick()` once per consumed tick, so identical accumulated real time produces identical authoritative ticks regardless of how frames were partitioned (subject to the documented cap). Frame delta is never passed into the simulation.

The provisional speed mapping is 1, 4, 12, 32, and 96 ticks per real second for Speed 1 through Speed 5. Keyboard and clock-button input remains client-local. The update chain applies queued authoritative commands before fixed-step advancement, so right-click replacement, Shift-right-click append, and `H` clearing are sequenced consistently. Commands may be applied while paused, but paused time advances no plan. Camera startup and `Home` reset derive pitch directly from the sanitized configured maximum; normal pitch clamping and controls remain unchanged.

The map-selection plugin consults the clock panel's rect when resolving hover and both primary-click and right-click input, so clicking the clock controls does not select or highlight the hex beneath the UI and right-clicking the panel does not issue a movement order.

The height-aware picker first clips the downward ray to the minimum and maximum authoritative tile-top heights. It projects that finite segment into fractional axial coordinates, adds a one-cell footprint margin, clips the rectangle to cached authoritative map bounds, and rejects any corridor wider than 12 coordinates on either axis. It then performs coordinate lookups only inside that corridor, ignores absent coordinates, intersects each present tile's horizontal top plane, and checks the hit point against the exact flat-top hex footprint. The nearest positive intersection wins; an exact distance tie uses ascending `(q, r)` coordinate order. Runtime work is `O(C)` for `C` corridor coordinates, with `C <= 144`, independent of total map tile count. The current camera's 25-degree minimum pitch and 1.85-world-unit terrain-height range normally produce a much smaller corridor. This avoids a physics engine, colliders, a picking plugin, and a full per-frame scan or raycast of all 331 tiles.

Nonvisual tests cover raised-top picking, elevated-tile occlusion, nearest-hit ordering, negative and absent coordinates, no-hit behavior, deterministic edge ties, camera pitch/yaw extremes, cursor-ray/map-space agreement, hover/click consistency, authoritative occupancy selection, empty-hex clearing, immutable simulation state during selection/planning, all six movement neighbours, terrain and integer elevation costs, friendly/enemy occupancy blocking, horizon inclusion, weighted-route choice, stable route ties and reconstruction, travel-time formatting, highlight precedence, forward/inverse coordinate conversion, map boundaries, camera controls, terrain values, presentation conversion of authoritative elevation for terrain and unit markers, calendar conversion and leap-year rules, clock tick accumulation and catch-up, clock keyboard and click controls, clock-UI map-click blocking, command-queue ordering before the clock advance, reachability-band rebuild, the new speed mapping, right-click order issuance and `H` cancellation, and that planning queries remain read-only while active movement orders execute.

The development-facing window title is isolated in the `product` module as `Project Echelon`. This temporary title does not affect crate names or stable data formats and can be replaced after public branding is decided.

Bevy is pinned at the workspace level to the 0.19 release and is enabled only by `ech_app`. The selected features cover the current windowed PBR renderer and its minimal built-in text UI without adding physics, a separate UI framework, GIS, or third-party picking.

## `ech_mapgen`: offline tooling

`ech_mapgen` is the boundary for future offline map-generation work. It currently prints a clear GIS-not-implemented message, includes the `ech_core` version in that message, and exits successfully. It has no GIS dependency and performs no ingestion or file generation.

## Determinism boundary

Authoritative outcomes must be reproducible from authoritative inputs in `ech_core` and `ech_sim`. Iteration and boundary tie rules that can affect outcomes require explicit ordering. Presentation may convert coordinates to floating-point world positions, choose materials, create Bevy entities, and remember current UI selection, but those values are visual only and must not feed back into simulation decisions.

The current terrain generator and its tile values are deterministic authoritative demonstration data in `ech_core`. Runtime units, unit roles, occupancy, placement validation, `FormationId`, formation records, independent-command capabilities, administrative parentage, structural policy, operational assignments, HQ and unit state, travel ticks, movement costs, routes, the simulation clock, commands, movement orders, contact friction, and hostile adjacency are authoritative in `ech_sim`. Stable IDs and serialized relationship records are future multiplayer state; private dense indices are rebuilt and never transmitted.

Material colors, meshes, world conversion, picking, lighting, highlights, Bevy entities, selected `FormationId`, selected `UnitId` values and primary unit, inspector focus/tabs, summary and row caches, OOB expansion/mode/scroll/visibility, debug-overlay visibility, panel layout, command queue, pause/speed controls, real-time accumulation, and clock widgets remain client-local presentation concerns in `ech_app`. They do not enter authoritative hashes or future replication. The same scenario and ordered future OOB commands therefore reproduce the same hierarchy without pointer values, allocation addresses, Bevy lifetimes, or platform memory layout.

Group movement, destination spreading, runtime OOB editing commands, operational-assignment mutation, command bonuses, attacking enemy hexes, smooth interpolation, zones of control, roads/rail, weather, combat, objectives, supply, AI, networking transport, rollback, save files, and detailed unit attributes are deliberately deferred.
