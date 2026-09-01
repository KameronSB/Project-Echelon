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
- A pure-Rust `ech_sim` runtime layer with stable unit and formation identities, typed deterministic stack capacity/load/cost queries, a validated flat authoritative Order of Battle, deterministic weighted movement planning, and authoritative replace/append/clear/group-area waypoint commands with explicit results. Movement-plan history remains queryable while a separate ordered active-plan index keeps fixed-tick work proportional to live plans. Each faction has two standard Infantry Divisions, each built from three manoeuvre Regiments of three manoeuvre Battalions (`3 × 3 = 9`); each side also has a separate independently commandable three-Battalion Regiment and a separate independently commandable four-Battalion Brigade arranged as two Regiments of two Battalions. These are prototype templates: the nine Battalions in each Division and four Brigade Battalions are available manoeuvre strength, not permanent all-forward requirements, and no support-unit model is implied.
- Authoritative adjacent-only attack commands using exact stable-`UnitId` snapshots, monotonically allocated `CombatId` values, direct one-combat-per-target indexing, multi-axis active/reserve participation, one-hour deterministic integer combat pulses, retreat/defeat, and capacity-safe automatic advance.
- One authoritative read-only attack-eligibility query shared by preview and command validation, with structured rejection reasons for disposition, Organisation, engagement, target, adjacency, authority, and participation capacity.
- Deterministic post-combat Organisation recovery over four-tick hourly pulses. Active stationary units recover 2 points, routed stationary units recover 4, hostile adjacency applies a 5000-basis-point modifier, and routed survivors reactivate at 25% of maximum Organisation. Moving, engaged, defeated, and zero-Organisation HQ profiles do not recover; Strength never recovers. Recovery-rule replacement validates the complete policy, distinguishes a change from a no-op or rejection, and rebuilds the indexed candidate set when accepted.
- Authoritative per-coordinate Neutral/Controlled territorial state with stable iteration and focused revision. All runtime coordinate entry shares one cause-aware occupancy/contact/control boundary: organised combat Battalions claim neutral or hostile territory when legally entering through ordinary movement, group movement, or combat advance; HQs, frontline-deploying units, and retreating Routed units do not. Formation-owned frontlines retain validated reference sectors and derive deterministic effective boundary chains from exact integer corner topology through a rebuildable cache keyed by order, control, and projection-policy revisions. Selected Force, Army, Corps, and Division commands can create a frontline or focus the one they already own; line length is independent of available unit count.
- Every frontline maintains a versioned manoeuvre roster separate from capacity-safe target assignments. A non-Corps roster follows the owner's current effective operational-descendant combat Battalions; a Corps roster is filtered through that order's explicit stable-`FormationId` participant set. Create and explicit edit commands reconcile immediately when applied; control, OOB, readiness, combat, manual-order, participation, and occupancy invalidations reconcile at the next deterministic tick boundary. Existing valid targets and matching routes are retained, while coordinate-indexed capacity and no-route dependencies wake only affected orders. A Corps still authors one normal frontline order: its effective frontage is divided into derived contiguous participating-subordinate sectors by integer largest-remainder allocation weighted by each participant's effective manoeuvre-Battalion count. Optional scenario demonstration lines remain available to tests/tools but are disabled in normal startup so they cannot silently claim a formation or its battalions.
- A Bevy 0.19 presentation prototype showing a radius-10 map of 331 raised flat-top hexes.
- `ech_app` converts authoritative fixed-point elevations into Bevy world heights, then renders deterministic plains, hills, and mountains with shared materials, lighting, and an angled orthographic camera.
- Operational-map camera controls for panning, zooming, rotating, immediately changing the viewing angle, dragging, and resetting the view, with bounded configuration and an effective camera floor at least 0.5 world units above the highest synthetic terrain.
- Sixty lightweight startup counters derived from authoritative units: fifty enlarged infantry Battalions place `II` inside the upper opening of their crossed infantry mark; the two physical independently commanded Regiment HQs use `HQ` plus `III`, the two Brigade HQs use `HQ` plus `X`, the four Division HQs use `HQ` plus `XX`, and the two scenario Corps HQs use `HQ` plus `XXX`. Runtime-created Corps allocate their own stable physical `XXX` HQ unit and the presentation reconciles its counter after startup. Faction colours remain unchanged and static symbol meshes are shared.
- Height-aware mouse hover, click, Shift-click, and drag-box selection against authoritative raised tile tops, with sorted same-faction unit selection, distinct tile/unit highlights, and development coordinate, elevation, and unit readouts.
- A command-oriented, collapsible OOB browser showing Force, Army, Corps, Division, and independently commandable formations, with a separate formation inspector, Ctrl-based formation multi-selection, explicit descendant-unit selection, independent HQ selection, cached viewport rows, and `O` visibility control. Two or more canonical eligible formations can be submitted through one deterministic transactional command to create a runtime Corps with a stable `FormationId` and direct operational attachments while leaving administrative parentage unchanged.
- A dark operational shell with the OOB at upper-left, the clock at upper-right, a themed lower-left inspector with neutral reusable portrait geometry and readiness bars, a persistent bottom card for each runtime-created Corps, and a contextual lower-centre toolbar made from reusable interactive buttons. One client-local UI-scale boundary converts viewport and camera-projection pixels into authored Bevy UI coordinates for every manual hit region; presentation responds consistently to 720p, 1080p, and 4K-class viewports. There is deliberately no minimap.
- A 24-game-hour reachable-area display and stable route preview using authoritative 15-minute travel ticks. Validated, persistent batched route layers show connected waypoint plans without uploading empty meshes: the selected route is strongest and other locally commandable active legs remain subdued after deselection. Both factions are locally commandable in the provisional sandbox; a future ownership/intelligence policy can narrow visibility.
- A deterministic continuous simulation clock with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, pause/resume controls, five selectable speeds, a fixed-step real-time accumulator with a per-frame catch-up cap, and a compact top-right clock interface.
- An offline map-generation placeholder; GIS generation and ingestion are not implemented.
- Automated tests cover deterministic coordinates and map generation, OOB and operational membership, Brigade composition, transactional Corps/HQ creation and placement, automatic/manual HQ positioning, single/double-click selection, contextual and explicit order collection, Corps-line participation/cleanup/sector weighting, indexed movement/combat/recovery scheduling, unified entry and territorial capture, frontline projection/deployment/retry policy, focused presentation invalidation, scaled UI hit regions, generated-mesh lifecycles, clock controls, and the map-generator command. Graphical appearance and native pointer interaction still require manual verification.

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

This builds and runs the Bevy presentation application. It opens a window titled `Project Echelon` and renders the complete synthetic radius-10 micro-hex map plus fifty Battalion, two Regiment-HQ, two Brigade-HQ, four Division-HQ, and two Corps-HQ counters. Each accepted runtime Corps creation adds one dedicated Corps-HQ counter. The display includes deterministic elevation, plains/hills/mountains, lighting, and an angled orthographic camera.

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

Bevy error B0001 reports overlapping mutable ECS queries and is not a Vulkan or graphics-driver failure. Project Echelon's combat presentation uses explicit reciprocal `With`/`Without` filters for its batched-arrow and detail-panel queries; a headless application-update test validates that the system can be initialized without a query conflict.

Camera controls:

- `W`, `A`, `S`, and `D`: pan relative to the current view.
- Mouse wheel: zoom in and out.
- `Q` and `E`: rotate around the viewed map point.
- Hold `R`: immediately make the viewing angle steeper and more top-down.
- Hold `F`: immediately make the viewing angle shallower.
- Middle-mouse drag: pan by dragging the map.
- `Home`: restore the startup view.

The optional `F3` development overlay reports camera pitch and other technical diagnostics. Pitch is clamped from 25 degrees to 75 degrees; startup and `Home` reset use the configured maximum.

Selection controls:

- Move the pointer over the map: highlight the nearest in-bounds micro hex in gold.
- Left click an occupied hex: a normal combat-unit click selects the hex and authoritative unit. A single click on an independently commandable physical HQ selects its represented formation without bulk-selecting descendants; Ctrl-click toggles an eligible HQ formation in ordinary formation multi-selection. A second click on the same HQ within 350 ms and eight authored UI pixels selects that formation's effective operational combat descendants through the same query as `Select combat units`. Double-click timing and pointer position are client-local only, and the remembered first HQ keeps this working in a stack.
- Friendly stacks hold four provisional stack points in stable `UnitId` order; both Battalions and HQs currently cost one point. Enemy co-occupancy is prohibited. One representative counter is rendered, prioritising the selected formation's HQ, selected units, the primary selection, combat units, HQs, and stable `UnitId`; stacks show a pale high-contrast black `load/capacity` badge. The stack tray retains every occupant for explicit selection.
- Left click an empty valid hex: select the hex and clear unit selection.
- Shift-left-click a same-faction unit: add or remove it without disturbing the rest of the selection. Opposing factions never coexist in one selection.
- Drag with the left button and release: select projected on-map counters inside the box. Shift-drag adds matching same-faction units. Small pointer motion remains a click.
- Move or click beyond the generated radius-10 map: reject the coordinate; clicking clears the selection.
- Press `F3` to show or hide selected-coordinate, unit, camera, route, and command diagnostics.

Order of Battle controls:

- Press `O` to show or hide the OOB panel.
- Click the disclosure area on a formation row to expand or collapse it.
- Command mode follows the current operational hierarchy and normally shows Force, Army, Corps, Division, and independently commandable subordinates. Use the header's `[DETAIL]` control for the full administrative hierarchy.
- Click an independently commandable formation label or its map HQ normally to replace the current formation selection. Ctrl-click toggles an eligible Division or independent Regiment/Brigade in the client-local multi-selection; selected rows receive primary/additional feedback. Clicking empty map space or using the normal deselection path clears it according to the active context.
- Formation multi-selection is canonicalised deterministically: if both an ancestor and one of its administrative or current-effective operational descendants are selected, the ancestor is retained and the redundant descendant is removed. This prevents a Battalion roster from being represented twice.
- With two or more canonical eligible formations under the same administrative Army, use `Create Corps`. One transactional gameplay command carries sorted stable `FormationId` values, allocates a stable Corps identity and a dedicated stable Corps-HQ `UnitId`, and makes the selected formations direct operational children without changing their administrative parents or consuming any subordinate HQ/Battalion. Initial HQ placement first prefers a capacity-safe friendly traversable rear cell in the 4–8-microhex Corps band, then minimises summed distance to the selected subordinate HQs and uses coordinate order for the final tie. When no boundary/rear-band candidate exists, the same stable subordinate-centrality order supplies a friendly traversable capacity-safe fallback; only the absence of every legal cell rejects the command. A formation already reporting directly to a runtime-created Corps is rejected before identity, HQ, assignment, or card mutation.
- Runtime-created Corps appear as persistent bottom command cards showing their designation, echelon, direct-child summary, and selection state. Clicking a card selects that Corps through the same formation toolbar and shared UI-scale/hit-testing boundary as other formation controls.
- For a selected Force, Army, Corps, or Division, `Front Line` begins drawing when that formation has no order; when it already owns one, the same button focuses the committed line for inspection, editing, or deletion. Deselecting that line returns to the formation commands.
- Use `Select combat units` in the formation toolbar to replace unit selection with deterministic descendant battalions.
- Click a formation's `[HQ]` area to select its on-map HQ as an individual unit; this explicit unit-selection path clears the formation multi-selection. Selecting descendant combat units does not implicitly include the HQ.
- Selecting an HQ, or focusing a formation with an HQ, draws one batched dotted command overlay. For a Corps this runs from its own `XXX` HQ to the physical HQs of its direct effective operational Divisions, Brigades, and independently commandable Regiments; other formations retain the reporting-Battalion view. Endpoint movement uses focused stable-`UnitId` position invalidation, so unrelated units and clock-only changes rebuild neither roster nor geometry. The lines and their managed mesh are presentation-only.
- OOB, inspector, toolbar, stack-tray, battle-detail, and clock clicks are consumed by the UI and do not select or order the map beneath them. Native buttons and manual hit regions share the same responsive UI coordinate conversion as their rendered content.

Movement orders:

- With explicitly selected unit(s) and the default `None` map tool, right-click a target directly. A hostile occupied target queues the existing adjacent Attack command only when at least one submitted combat unit is eligible; any other target queues the existing single/group Move command, with Shift requesting append. An HQ may move only to a friendly-controlled destination along a friendly-control-only route and cannot initiate Attack, so a neutral/hostile HQ move or HQ-only hostile right-click is rejected with typed feedback.
- `Move` and `Attack` remain alternate explicit workflows. Choose `Move` for movement/reachability preview and move-only right-click orders, or `Attack` for attack preview, typed eligibility feedback, and attack-only right-click orders. `Move` shows informational reachability-band outlines at 12 hours (cyan) and 24 hours (amber); these bands do not limit orders.
- In `Move` mode, hover a reachable coordinate to preview a raised deterministic arrow route and display its travel ticks plus formatted game hours/minutes.
- In `Move` mode, hover an occupied, invalid, or unreachable coordinate to receive an unavailable indication instead of a false route.
- In `Move` mode, right-click any reachable valid empty coordinate on the loaded map to replace the remaining plan; Shift-right-click appends another waypoint without a 24-hour distance cap. Later legs are calculated only when needed.
- The selected unit shows its complete connected waypoint chain: the stored active leg is authoritative, while later display legs are cached advisory paths. Other locally controlled active orders retain subdued active-leg arrows after deselection. Both sides are locally controlled in this sandbox; multiplayer ownership and intelligence filtering remain deferred.
- With multiple selected units, right-click sends one stable-`UnitId` group-area intent; Shift-right-click appends per-unit waypoints. The authoritative expansion uses bounded target rings, temporary command-local stack slots, deterministic constrained-first assignment, and may return partial success. Selected formation descendants exclude HQs unless the HQ is explicitly selected.
- Unit commands use one exclusive client-local map tool. `None` owns contextual right-click collection without a preview; `Move` owns only movement preview and movement/group right-click; `Attack` owns only attack preview and attack right-click; Front Line Draw/Edit owns neither ordinary order flow. Selecting another map unit clears an explicit tool, including Shift-additive selection. Invalid attacks show the shared authoritative rejection reason and queue no empty command. Eligible selected Infantry Battalions create or join the target's existing combat; HQs are rejected. Six active attackers, four active defenders, and four active attackers per direction are provisional limits, with excess eligible units held in deterministic reserve. Only the explicitly clicked hostile target can select Attack: encountering an enemy later on an arbitrary movement route does not trigger attack-on-contact, automatic combat, or post-combat continuation. Active-combat arrows and already-issued movement routes remain status presentation in every tool.
- Regiment/Brigade, Division, and Corps HQs use the ordinary authoritative movement-plan and fixed-tick execution machinery. When an HQ's formation owns a frontline, or directly participates in a Corps line, its relevant effective line/derived sector schedules a rear-position check. Desired/acceptable inclusive distance bands are Regiment/Brigade `1–2`/`1–3`, Division `2–4`/`1–6`, and Corps `4–8`/`2–12` microhexes. A valid cell must be friendly controlled, traversable, capacity-safe, closer to the friendly edge than its opposing mate, and reachable through friendly territory. Integer ranking uses desired-band penalty, summed distance to the responsibility's friendly-edge coordinates, then stable coordinate order; the chosen target becomes a normal movement plan rather than a teleport.
- Acceptable bands provide hysteresis: an HQ already at, or already moving toward, any still-acceptable rear cell keeps that position/plan even when another cell scores slightly better. A successful direct replacement, append, or group-area player order records the assigned HQ destination as a formation-specific preference and tries it before automatically ranked cells while it remains friendly-reachable and inside the acceptable rear area; neutral/hostile, invalid, unreachable, wrong-side, too-near, or too-distant preferences are discarded. Frontline geometry/participation/operational responsibility changes enqueue only relevant HQ checks; effective projection is compared before scheduling, so a settled front, an unchanged distant reprojection, and an unrelated Battalion move cause no repeated HQ rescoring or route search.
- Each active engagement has one terrain-anchored `A#/D#` battle marker. Clicking it opens a client-local details panel with close and pin controls. Unpinned completed results remain for three real seconds; pinned results remain until closed. Marker and panel input is consumed before ordinary map commands, while Front Line Draw/Edit owns its pointer and deliberately ignores combat markers.
- Stack, selection, formation, and combat-group inspectors derive integer personnel and maximum-Strength-weighted Organisation readiness. HQs and defeated units do not contribute, routed units remain explicit, equipment is unavailable, and effective readiness currently equals personnel readiness.
- Low-opacity blue/red batched overlays derive from authoritative control without replacing terrain materials. A separate thin line uses the authoritative canonical shared-edge query and remains visible even without an order. Committed frontlines render their effective current-boundary chain as a thick faction-backed rail with repeated friendly-facing teeth, remain offset toward the owning side, and are hit-tested through that effective geometry. Hovering one shows the authored owner and echelon; a Corps sector also shows its responsible direct operational subordinate and current operational command chain. The tooltip is calculated from effective geometry and derived sector allocation only and never changes simulation state. `FrontLineCoverageLevel` reports organised combat Battalions currently associated with the order per distinct frontage microhex: blue for at least two, green for at least one, yellow for at least three quarters, orange for at least half, and red below half. The numerator is roster readiness, not immediate deployability: an organised engaged or manually overridden member, or one without a current target, still counts. Colours never limit drawing or override stack capacity.
- Select an independently commandable formation with a valid authoritative command node, then use the `Front Line` toolbar button. If the formation already owns a line, the button focuses it directly; otherwise it starts drawing. Left-click/drag across valid control-boundary edges; skipped connected edges are filled deterministically. Release samples the final pointer coordinate, and an invalid final extension remains visibly unconfirmable. Press Enter or `Confirm` to queue the valid reference command; Escape or `Cancel` discards the client-local preview. Edit starts from stored reference intent, and its first valid new stroke replaces that client preview so even an unresolved sector can be redrawn.
- When a create or explicit edit command is applied, it immediately reconciles deployment and queues ordinary movement constrained to friendly control. A newly created Corps line snapshots all then-eligible direct operational Division, Brigade, and independently commandable Regiment formations into a sorted stable-`FormationId` participation set. Participation is separate from operational attachment: attaching another eligible formation later does not silently add it to an existing line. The one authored Corps chain is partitioned only among explicit participants. Integer largest-remainder shares use represented effective manoeuvre-Battalion counts, then stable operational order and `FormationId` for ties; the resulting ranges are contiguous, non-overlapping, preserve line order, and cover every usable slot exactly. Represented strength means combat-capable, positive-Strength, non-defeated Battalion leaves and deliberately ignores Organisation and Active/Routed state. A participant receiving no slot has a zero-length reserve sector; a non-empty frontage with no represented strength is typed unavailable. Each participant's currently deployable Battalions deploy only inside its sector. Later control changes reproject effective geometry immediately, while assignment stretch/rebalance occurs at the next deterministic tick boundary. An unresolved line retains editable intent but releases its roster, assignments, claims, and owned movement.
- Defeated, out-of-roster, and invalid-owner cases remain unavailable until order or membership state changes. `NoCapacity`, temporary `NoRoute`, engagement, routing, and direct/group movement overrides are transient: focused occupancy, reservation, combat, readiness, membership, geometry, and control invalidations retry only affected lines at a deterministic tick boundary. An idle settled line is not retried every tick.
- While a Corps-owned frontline is selected, select an eligible direct subordinate Division, Brigade, or independent-Regiment HQ. The frontline context remains active and the toolbar shows `Remove from Front` when assigned or `Assign to Front` when unassigned. That reliable button and the optional Ctrl-click HQ shortcut both queue the same authoritative `SetFrontLineParticipation` command. Repeated Ctrl-clicks over a same-hex HQ stack cycle eligible HQs in stable `UnitId` order and wrap; outside a Corps-line context, Ctrl-click remains ordinary formation multi-selection. Removing participation does not detach or reparent the formation: it receives no sector or weight, its Battalions release that Corps line's claims/routes without being automatically moved elsewhere, its own authored line remains intact, and its HQ remains a dotted-line Corps subordinate. Re-adding it triggers deterministic repartitioning; if it later leaves the Corps operational hierarchy, validation removes its stale participation and releases the same derived state.
- Separate authored formation-owned orders may overlap the same physical sector; they are not merged or jointly owned. Creating or attaching a Corps never silently deletes a subordinate's existing order. Each Battalion has at most one responsible order, with the deeper current effective formation taking precedence and the lower stable frontline order ID breaking equal-depth ties. A Corps line's participation/derived sectors are internal deployment responsibility under that one Corps order, not operational attachment or joint authorship. Frontlines never automate attacks.
- An ordinary single click on an independently commandable on-map HQ counter selects its formation. A qualifying second click selects effective operational combat descendants without selecting the HQ; explicitly selecting the physical HQ through the OOB `[HQ]` control or stack tray selects only its `UnitId`. Thus right-click after a single HQ selection moves the physical HQ, while right-click after double-click/`Select combat units` orders the selected combat descendants. Every toolbar click prints a development diagnostic to the terminal, including the selected inspector unit and formation for Front Line activation.
- Press `H` to clear the remaining plan without changing the unit's authoritative hex.
- The client keeps active formation, selected physical HQ/unit, and selected frontline context as separate local concepts. The contextual toolbar shows optional explicit Move, Attack, and Halt actions for unit selection; Select combat units, Create Corps when eligible, and the create-or-focus Front Line action for formation selection; Edit/Delete/Deselect plus context-sensitive Assign/Remove for a committed Corps frontline; and Confirm/Cancel while drawing or editing. Clicking a Corps-owned line focuses its owning Corps, clears generic unit selection instead of bulk-populating descendant `UnitId`s, retains the line for edit/delete/assignment, and exposes compact assigned/unassigned and derived-sector responsibility. Selecting an eligible subordinate HQ changes the participation subject without discarding that line context; Deselect explicitly exits it. Delayed button tooltips describe enabled actions and typed disabled reasons, and hidden toolbar nodes do not capture map input.
- Left click retains the existing hex/unit-selection behavior and does not itself issue an order.

Simulation clock:

- The application starts paused at `1 January 1935, 00:00` with Speed 1 selected.
- The top-right strip shows the current date, 24-hour time, paused/running state, and selected speed level, plus clickable `[-] [Pause/Resume] [+]` and `1 2 3 4 5` controls.
- `Space`: pause or resume. `Minus`: decrease selected speed. `Plus`/`Equals`: increase selected speed. `1` through `5`: select Speed 1 through Speed 5.
- The provisional speeds advance `1, 4, 12, 32, and 96` authoritative ticks per real second; with a 15-minute tick this is `15 minutes, 1 hour, 3 hours, 8 hours, and 24 hours` of in-game time per real second.
- Changing speed while paused does not resume time. Speed does not wrap below Speed 1 or above Speed 5.
- Authoritative time advances only in whole 15-minute ticks; frame delta is never passed into the simulation. A per-frame cap limits catch-up after a stall, and retained excess time is preserved for later frames (clamped only to prevent a permanent spiral).
- Each authoritative tick advances the clock, refreshes operational-boundary state, reconciles pending frontlines, processes the ordered active-movement and due-combat indexes, refreshes recovery eligibility for changed units, and processes only due indexed Organisation-recovery candidates. Every fourth tick, reserves are validated/promoted, combat applies simultaneous deterministic integer loss budgets, and eligible stationary units recover Organisation. Two, three, and four-or-more active axes add provisional 10%, 20%, and 30% integer attack pressure. Routed defenders retreat only to friendly-controlled legal hexes and never capture; if none exists they are defeated. Organised advance-eligible attackers enter the vacated target through the same capture boundary used by movement, ranked by primary axis, Organisation, Strength, then stable ID, never exceeding stack capacity. Combat finalisation clears target, active-ID, and every participant engagement index while retaining history.
- Gameplay input from the map, toolbar, keyboard, and frontline tools queues after the current frame's authoritative phase and is applied together at the next deterministic command boundary, before that boundary's fixed-tick advancement. Clock pause/speed controls remain immediate client-local presentation state. Paused time accepts gameplay commands but processes no movement progress.
- Clicking the clock controls does not select the map beneath the UI.

Picking constructs a Bevy cursor ray, derives a small bounded coordinate corridor through the map's authoritative elevation range, and tests only those raised hexagonal top surfaces. The same UI-scale context converts cursor, camera-projected marker, drag-box, and panel coordinates before hit testing. Click selection performs one authoritative occupancy lookup for the picked coordinate. Box selection projects on-map unit positions only when a drag completes, so it does not scan units every frame. Movement and OOB queries are read-only; Bevy only displays their ordered results. These systems use no physics engine, per-tile or per-unit colliders, GPU readback, or picking plugin. Close the window normally, or press `Ctrl+C` in the terminal, to stop the application. A working graphical environment and graphics adapter are required.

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

This tests stable unit and formation identity, OOB validation and effective operational traversal, transactional Corps creation, manoeuvre-strength queries and proportional subordinate-sector partitioning, occupancy and authoritative entry, indexed movement/combat/recovery scheduling, territorial control, frontline projection/deployment/retry behavior, route outcomes, and deterministic tie-breaking without launching Bevy.

## Deliberately not implemented

The current slice implements only narrow runtime Corps creation and stable-`FormationId` participation toggles for that Corps's own frontline. It does not include a general OOB editor, runtime Army or Army Group creation, arbitrary ad hoc battlegroups, general operational reassignment tools, Corps deletion/management, assignment of unrelated/non-direct formations to a line, command bonuses, support attacks, joint authorship of one frontline order, offensive lines, attack-on-contact along a movement route, post-combat route continuation, attack or battle-plan automation, detailed frontage combat effects, artillery, armour modelling, entrenchment, leaders, fog of war, smooth interpolation, AI, alternating turns, zones of control, roads, railways, weather, objectives, victory, supply, economics, technology, diplomacy, equipment inventories, naval or air systems, GIS ingestion, imported terrain, save files, physics, network transport, final artwork, or final public branding. Frontline deployment remains deterministic defensive positioning through existing legal movement; a Corps line uses explicit participants and derived subordinate sectors rather than independent authored child orders.
