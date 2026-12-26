# AGENTS.md

## Project identity

- **Development name:** Project Echelon
- **Internal short code:** ECH
- **Machine-readable short code:** `ech`
- **Public title:** not yet selected
- **Current public-title candidates:**
  - Iron Echelon
  - Echelon: Iron Front

Use **Project Echelon** in development documentation, diagnostic output, temporary window titles, and internal discussion until a public title is selected.

Use `ech` for project-owned crate and package names where a short machine-readable identifier is useful:

- `ech_core`
- `ech_sim`
- `ech_app`
- `ech_mapgen`

Do not force `ech` into standard ecosystem filenames or generic repository files. Keep names such as `AGENTS.md`, `README.md`, `Cargo.toml`, `Cargo.lock`, `LICENSE`, and standard source filenames unchanged unless there is a functional reason to rename them.

Treat both public-title candidates as provisional. Do not embed either candidate into crate names, stable APIs, save formats, scenario identifiers, asset formats, or other difficult-to-change technical interfaces unless explicitly instructed.

## Project overview

Project Echelon is a top-down 3D operational wargame written in Rust.

The game uses:

- 3 km-side micro hexes.
- Synthetic radius-four macro hexes containing exactly 61 micro hexes. Northern Italy V2 instead uses its loaded radius-eight membership: 16 parents with 23..217 active children, including clipped macros. Never apply the synthetic partition or inherited V1 metadata to V2 terrain.
- Battalion-level tactical simulation.
- Division, corps, and army operational views.
- Bevy 0.20.0 for presentation and rendering (minimum Rust 1.97.1).

The authoritative simulation must remain independent from Bevy.

The first-slice scope below is historical. Preserve the already implemented
save/load, V3 river, supply and logistics systems described in README.md and
docs/architecture.md; their presence does not authorize further gameplay work.
See [Bevy 0.20 migration](docs/bevy-0.20-migration.md) for engine compatibility,
isolated verification and the retained UI input boundary.

## Current development objective

Integrate new gameplay mechanics into **Northern Italy — Free Play**, the
canonical Northern Italy V3 sandbox. Add another player-facing scenario only
for a distinct play experience. Keep specialised test setups and historical
scenarios in Developer / Legacy with their original IDs, CLI aliases, map
bindings and save compatibility.

[The national opponent](docs/operational-ai-v2-dynamic-frontlines.md)
is an explicit new-game choice for Free Play. Preserve the default manual
sandbox, paused takeover, versioned exclusive country control and existing
scenario opponents. The scope exclusions below still apply to new work.

Keep Army scopes on the proven open primary. A separate pocket requires
its own orders. Retain parent exclusions on every delegated child and
keep defensive observation, national review and command admission separate.

Build the first technical vertical slice only.

The first vertical slice includes:

- A Rust Cargo workspace.
- Pure Rust micro-hex coordinates.
- Pure Rust macro-hex partitioning.
- A synthetic raised 3D hex map.
- Operational-map camera controls.
- Mouse hover and click selection.
- A scenario menu with fresh paused Original and Northern Italy V2 sessions, checked-in experimental imported terrain, a preserved terrain legend, and optional display-only fitted rivers.
- A presentation-only zoom-based macro unit overview with actual projected-size hysteresis, explicit Auto/Macro/Micro overrides, bounded faction-separated badges and paged breakdowns, accurate current formation presence fractions, selected-unit and battle discoverability, and a terrain-only tint toggle.
- A compact flat authoritative Order of Battle whose standard prototype Infantry Division contains three manoeuvre Regiments of three manoeuvre Battalions each, alongside a separate independently commanded three-Battalion Regiment; the nine divisional Battalions are available manoeuvre strength, not a rule that all nine remain permanently forward.
- A provisional Force, Army, Corps, Division command hierarchy with independent-command capability, non-destructive operational assignments, and one narrow transactional runtime command for creating a Corps from selected Division/Regiment-level formations without changing their administrative parentage.
- Deterministic client-local unit selection, Ctrl-based independently commandable formation multi-selection, cached command-OOB browsing, formation-summary presentation, and bottom command cards for runtime-created Corps formations.
- Deterministic authoritative queued and group-area movement commands with retained history and indexed active work, one-per-target multi-axis adjacent combats with complete engagement cleanup, validated Organisation recovery/reactivation, explicit attack eligibility, active reserves, organisation/strength loss, retreat, capacity-safe advance, clickable battle details, typed bounded stable-ID micro-hex stacking, batched route/combat presentation, explicit operational contexts and map tools, contextual command buttons, enlarged role/echelon counters, and client-local dotted command relationships.
- Stable generated-mesh layers, retained/pinnable combat details, derived readiness summaries, unified authoritative territorial capture with batched faction tint and exact derived boundaries, and formation-owned frontline reference sectors with deterministic effective reprojection, client-local drawing/editing/selection, direct Force/Army/Corps/Division owned-frontline focus, deterministic current-operational-descendant assignment and friendly-territory deployment, focused retry scheduling, coverage-density warnings, unresolved warning presentation, and integer-weighted contiguous direct-subordinate sectors derived from one Corps-authored line.

The first vertical slice does not include:

- Economics.
- Technology or research.
- Diplomacy.
- Supply.
- Naval or air systems.
- Further GIS ingestion or terrain regeneration beyond the checked-in Northern Italy V2 scenario.
- Additional imported terrain models or changes to the existing terrain classification without an explicit task.
- Detailed graphics.
- Multiplayer.
- Network transport, save files, runtime Army Group creation, and arbitrary ad hoc command-group creation.
- Command bonuses and formation-derived combat effects.
- General operational/strategic AI and battle-plan automation beyond explicit bounded offensive local coordination, formation operational reserves and shallow secured-breach exploitation, defensive frontline deployment/redeployment and the opt-in [Operational Command Intelligence V1](docs/operational-command-intelligence-v1.md) policy for assigned operations.
- Final public branding.

Do not implement out-of-scope systems unless explicitly requested.

## Repository architecture

The intended workspace structure is:

- `crates/ech_core`
  - Authoritative simulation and game rules.
  - Must not depend on Bevy.
  - Prefer deterministic, testable, pure Rust code.

- `crates/ech_app`
  - Bevy application and 3D presentation.
  - May depend on `ech_core`.
  - Contains rendering, camera, input, and presentation state.

- `crates/ech_sim`
  - Authoritative runtime units, occupancy, fixed-tick commands, and flat OOB state.
  - May depend on `ech_core` but must not depend on Bevy or presentation crates.
  - Stable IDs cross scenario, command, snapshot, and future network boundaries; dense OOB indices remain private runtime caches.

- `crates/ech_mapgen`
  - Offline map-generation tools.
  - May depend on `ech_core` when shared coordinate types are needed.
  - Must not contain runtime simulation logic.
  - Existing Northern Italy offline compiler/reference tools are separate from runtime loading. Do not expand GIS support or regenerate the checked-in map without explicit instructions.

Dependency direction must remain:

```text
ech_app -> ech_core
ech_app -> ech_sim -> ech_core
ech_mapgen -> ech_core
```

`ech_core` must never depend on `ech_app`, `ech_mapgen`, Bevy, or rendering code.

## Naming rules

- Use `Project Echelon` for the development-facing product name.
- Use `ECH` in prose when referring to the internal project code.
- Use lowercase `ech` in crate names, package names, command names, and project-specific filenames.
- Prefer descriptive names over adding `ech` mechanically.
- Do not rename standard files merely to add the project code.
- Use `Project Echelon` as the temporary application window title.
- Keep the public title configurable or isolated so it can be changed later without renaming internal crates.

## Gameplay and UI/UX design reference

Hearts of Iron IV (HOI4) is Project Echelon's primary reference for grand-strategy accessibility, interaction design, interface organisation and established gameplay conventions.

When implementing or redesigning a feature that has a comparable HOI4 mechanic:

- Research and inspect the actual HOI4 feature, interface and player workflow before implementation.
- Default to familiar HOI4 interaction patterns, shortcuts, navigation, panel placement, visual hierarchy and feedback unless the user explicitly requests a different approach.
- Default to HOI4 gameplay conventions where compatible with Echelon's architecture and design objectives, unless explicitly instructed otherwise.
- Prefer map-preserving side panels for national management and compact centred popups for detailed editors.
- Prefer visual controls, recognisable symbols, meaningful progress bars and contextual tooltips over developer-oriented text lists.
- Make primary features discoverable through visible buttons. Keyboard shortcuts must supplement, not replace, visible navigation.
- Preserve Project Echelon's deeper Battalion-level simulation, command hierarchy, organic organisation, support companies, geographical mechanics and deterministic authoritative architecture.
- Use original project-owned visual assets and code. Do not copy proprietary HOI4 textures, artwork, fonts, source code or other protected assets.
- Document intentional deviations from the HOI4 reference and explain why they improve Echelon.
- Include rendered before/after evidence, real interaction testing and guided gameplay scenarios for significant UI changes.

A feature is not considered complete merely because its underlying simulation works. Its normal player workflow must also be discoverable, intuitive, visually coherent and usable without developer knowledge.

## Engineering rules

- Keep authoritative game logic independent from Bevy ECS.
- Keep national planning in `ech_sim` behind an explicit host grant. Use
  bounded fixed-tick reviews, own-side observations and the faction-aware
  local estimator. Submit through normal validated country commands.
  Never infer authority from UI selection or a subordinate policy. Persist
  every future-affecting decision and deadline. Older saves stay manual at
  country level. Keep display history out of command decisions.
- Keep commander shelf selection, expansion and child paging independent,
  keyed by stable IDs. Preserve parent access, assignment gestures and
  session reset behaviour when changing the shelf.
- Keep commander policies local to a stable command. Manual is the default, Assisted requires explicit approval, and Delegated needs the relevant permissions. Preserve the country actor, current operational authority, player overrides and the original execution systems. Store future-affecting observations, review schedules, requests and suspension ownership in simulation saves. Inspectors and diagnostics must only read retained evidence.
- Keep macro overview aggregation, view policy, selection and tint settings in `ech_app`; never merge simulation units, create formations/HQs, or alter movement or command authority to implement zoom levels.
- Derive imported macro membership from the current loaded cells and actual map footprint, including partial parents. Cache faction-separated counts on occupancy, OOB structure, effective membership, assignment time boundaries, map and visibility changes; camera motion must only project cached summaries, never rescan the world per badge.
- Count each physical on-map Battalion once under its current effective Division, or the appropriate independent Brigade/Regiment/fallback formation. Presence `6/9` means six local Battalions out of nine known current on-map members, including reserves; it is not strength or readiness. Count physical HQs separately, exclude them from denominators, omit removed/off-map units and hidden factions, and never invent an unknown denominator.
- Base automatic overview transitions on actual camera projection with distinct enter/exit thresholds and retain explicit overrides. Preserve selected-unit and active-battle discoverability, bound badges and local breakdown rows, and route overlap/overflow through the breakdown. Formation/unit rows reuse OOB/inspector selection; summary interaction must not issue orders, move the camera implicitly, or replace a formation command roster with its local occupants.
- Terrain-only display hides faction tint without changing ownership, terrain data/classification, legend or boundary geometry. Preserve current Northern Italy V2 assets and keep river repair, urban-threshold changes, combat and AI changes outside overview work. See [Zoom-based macro unit overview V1](docs/zoom-macro-unit-overview-v1.md) for controls, cache boundaries, verification and known display limits.
- Wrap important external-library types behind project-owned types.
- Prefer deterministic algorithms and stable iteration order.
- Armies delegate ordinary operational intent through Corps. Army creation preserves selected Corps and creates missing Corps; an Army source never owns Battalion execution. Structural changes remain explicit transactions.
- Keep formation execution capability-based: use stable `FormationId`, effective operational membership, and explicit participant snapshots rather than nominal echelon or administrative ancestry. Do not silently absorb later attachments into active operations.
- Retain planner decisions, failed-contact latches, and retry inputs that affect future outcomes in authoritative state and equality/serialization. Disposable caches, frontend polling, render timing, and unordered iteration must never change planning results; preserve the future multiplayer command/state boundary without speculative networking infrastructure.
- Keep operational reserve identity, breach provenance, commitment envelopes and depth history authoritative. Limited exploitation stays pinned to its original breach; later captures or reactivation must not reset its depth budget. Preserve local responsibility, friendly connection and failed-contact latches.
- Keep effective frontage component IDs, allocator state, continuation lineage, cycle seams and defensive cohorts authoritative and serializable. Discover components through bounded local contact continuity; never acquire unrelated boundaries or extend responsibility merely because a search corridor includes them. Publish complete topology generations and keep historical presentation separate from current authority. Offensive source identity and automatic contact must remain on the explicit primary lineage; secondary containment must not inherit objectives or exploitation.
- Effective component geometry is independent of containment staffing, readiness and offensive roles. Every committed closed component must convert to a complete non-degenerate render/hit cycle, including its seam; reject a whole replacement presentation if any component conversion is incomplete. Contact-coverage audits must distinguish local search contacts from owned responsibility and retain solver observations only as disposable diagnostics, never as eligibility, retry or lineage authority.
- Keep boundary-anchored containment topologically open: authoritative endpoint anchors prove actual map absence using exact domain identities, and sealing witnesses never become contact render/hit edges. Retain ordered local contact replacements separately from committed display generations; inherit new contact only from complete owned replacements. Measure source continuity against all descendants through a split and preserve the explicit open primary lineage. Authored edits replace continuation geometry with new intent while preserving primary source identity. Reject an invalid secondary candidate as a whole without erasing independently valid components; invalid primary or inconsistent topology authority still fails closed.
- Canonicalise provisional line drawing with exact graph identities before submitting Create/Edit commands. Loop erasure is an authoring operation only; never use it to repair effective frontline projection or weaken final geometry validators.
- Change player execution policy only through explicit serializable commands. Keep tuning in the simulation's versioned rule policies, never in UI code.
- Keep enemy strength observation behind a replaceable faction-aware estimator boundary. Reuse actual combat values for estimates; do not introduce a parallel combat-resolution formula.
- Manual queues override offensive automation in full. Automatic contact failure requires explicit reactivation; posture changes and previously holding participants must not bypass that failed-contact latch.
- Replace order ownership only after command admission succeeds. In a partially accepted batch, rejected units retain their existing orders and shared-combat ownership so later lifecycle commands can release them correctly.
- Planner wakeups must cover every authoritative input they consume, including nearby nonparticipants whose readiness affects local support or enemy estimates. Use focused coordinate notifications and input equality instead of global replanning.
- Measure representative simulation work before optimising it. Compare exact consumed thresholds and combat state, not incidental scheduling revisions; test work bounds and decision equivalence instead of machine-specific timing limits.
- Publish complete frontline presentation geometry for one committed generation, with shared joins constructed before sector splitting. Rendering and hit tests must consume that same geometry; failed conversion must not silently drop individual edges. Pending projections must not display speculative effective geometry under the previous generation. Retain the last complete committed presentation while replacement is pending, including when paused; a committed unresolved result replaces it with warning geometry. Historical display snapshots must never unblock authoritative planning. Publish generated mesh changes before asset events and visibility evaluation.
- Participant role highlighting and stable-UnitId selection are client-local operations. Reuse ordinary unit selection without changing membership or administrative parentage; later actions based on those IDs must cross the explicit GameCommand boundary.
- Diagnostic reads must not run projection, pathfinding or HQ/planner solvers. Work counters and last-solver observations are disposable, never command inputs or retry authority.
- Publish shared-combat participation and engagement-index changes together. Preserve `validate_combat_indexes()` and check partial routing, support withdrawal, lifecycle cancellation, membership removal, and unrelated combat transitions in focused tests.
- Test negative coordinates and boundary conditions.
- Avoid hidden global state.
- Avoid unchecked indexing and unnecessary panics.
- Do not add dependencies without explaining why they are needed.
- Do not upgrade pinned dependency versions unless explicitly requested.
- Do not add a physics engine for hex selection.
- Do not add one collider per hex.
- Do not add a third-party picking plugin during the first vertical slice.
- Do not begin GIS work prematurely.
- Do not introduce final public branding while the title remains undecided.

## Rust conventions

- Use stable Rust.
- Format code with `cargo fmt`.
- For Rust files loaded with `include!`, also run `rustfmt --edition 2024 --check` directly on the included files; `cargo fmt` does not discover them.
- Treat Clippy warnings as errors.
- Prefer explicit error handling over `unwrap()` and `expect()` in production code.
- Small, justified `expect()` calls may be used in tests or where an invariant is proven and documented.
- Public types and non-obvious algorithms should have concise documentation.
- Tests should be deterministic.

## Required verification

After modifying code, run:

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

Run relevant binaries when appropriate:

```bash
cargo run -p ech_mapgen
cargo run -p ech_app
```

Do not claim a command passed unless it was actually executed.

For macro-overview changes, run the focused `cargo test -p ech_app macro -- --nocapture` and `cargo test -p ech_app overview -- --nocapture` filters as well. Cover split Divisions, independent formations, physical HQ exclusion, reserves, effective reassignment/expiry, movement/removal, partial V2 membership, visibility filtering, zoom hysteresis, selection and unchanged simulation state. When native execution is available, inspect dense overview and close views; `ECH_OVERVIEW_CAPTURE=1` with `cargo run -p ech_app -- --scenario=italy` enables the opt-in renderer capture probe. Do not regenerate map assets for this check.

If the graphical application cannot be launched because the environment has no display, report that limitation clearly instead of claiming success.

## Working procedure

Before editing:

1. Inspect the repository.
2. Summarise the relevant existing structure.
3. Present a concise implementation plan.
4. Identify ambiguities or risks.

During implementation:

1. Make only changes required for the current task.
2. Avoid unrelated refactoring.
3. Keep simulation and presentation concerns separated.
4. Add or update tests alongside behaviour changes.
5. Preserve the internal naming rules in this file.

After implementation:

1. Run the complete verification suite.
2. Report every changed file.
3. Report the exact commands run and their results.
4. Mention unresolved limitations or assumptions.
5. Do not commit automatically unless explicitly instructed.

## Git discipline

- Primary solo development uses main by default. Do not create a feature branch merely to start a goal. Parallel subagents that modify files must use isolated worktrees/branches or another explicitly safe isolation arrangement; the primary agent integrates their reviewed work into main. Preserve user changes, use small coherent commits, validate before publication, and never rewrite published history without explicit authorisation.
- Complete one milestone at a time.
- Keep commits small and focused.
- Do not combine unrelated milestones.
- Never rewrite published history.
- Never discard user changes without explicit permission.
