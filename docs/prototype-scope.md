# Prototype scope

[Operational Command Intelligence V1](operational-command-intelligence-v1.md)
permits opt-in advice and bounded delegation on assigned operations, including
support requests, eligible reserve commitments and safe offensive suspension
and resumption. Players still author geometry and organise formations.
Country-level autonomy, new opponent strategies and networking remain outside
this milestone. Older AI exclusions below describe their respective slices.

V1.3 includes explicit Army formation with mandatory Corps, stable strength/locality allocation, Army operational delegation, bounded Corps objectives, capable formation reserve designation, Critical-gap priority and explanations, and offensive reorganisation on the retained objective. Each side gains one standard Division. See the [V1.3 report](operational-command-reserve-v1.3.md) for boundaries and verification; these additions supersede the earlier Army exclusions below.

## Operational Cohesion V1.2

The slice now includes bounded actual-coverage observations and local gap duties,
reserve targets subordinate to minimum coverage, and event-driven reintegration
after temporary ownership ends. Existing fallback lines support forgiving map
selection and transactional successor plans; relevant local changes can suspend
compromised destinations and routes. Per-offensive-plan Enemy Handling controls
bounded containment/reduction tasks without replacing the main objective.

These additions preserve committed topology, capability-based authority, manual
queues and existing movement/combat. They introduce no logistical isolation,
surrender, strategic pocket doctrine or global idle-unit planning. The original
playtest state was not supplied, so specific visual holes are not claimed to have
been reproduced. See the [V1.2 guide and report](operational-cohesion-v1.2.md).

## Defensive Operations V1.1

The slice includes the V1 retained threats, physical reserves, reinforcement,
arrival-before-relief rotation and scoped counterattacks. V1.1 adds mouse controls,
Standard Defence for new interactive frontage, Hold / Preserve Line policy,
local continuity observations, corridor-widening/restoration counterattacks,
and parent-owned coordinated fallback positions with physical staged movement.

Automatic withdrawal now requires explicit **Allow local withdrawal** intent;
Hold and Preserve Line never authorise it. Three opt-in Northern Italy V3
encounters exercise adequate defence, reachable reinforcement and overextension
using a finite command script, not general opponent objective selection.
See [the defensive encounter milestone](defensive-encounter-v1.md).

Fallback authority follows the owning FormationId and current operational
responsibility. Participant snapshots do not absorb later attachments. There is
one parent plan with ordered subordinate segments, with manual orders and player
offensives retaining priority. The existing HQ solver follows established rear
responsibility. Contact topology and territorial capture remain independent.

This first version admits fallback only for a resolved single component and
stops at frontage-owner authority: no subordinate approval/negotiation framework.
Automatic candidates are at most two cells deep; larger manual lines remain
bounded. Logistics, supply isolation, surrender, strategic retreat, sophisticated
bounding doctrine and networking remain excluded. See the
[V1.1 guide and report](defensive-operations-v1.1.md).

The earlier topology/offensive milestone descriptions below retain their original
scope; the explicit defensive-operation extension supersedes their blanket
statements excluding defensive AI and planned withdrawal.

## Frontage Topology V1

Earlier stabilisation added passive selected-front coverage audits (`F3`, exact edge dump
with `F4`), complete conversion checks, third-tile terrain clearance at open joins,
and more transparent idle battle-label backing during frontage inspection. It
did not change contact ownership, component lineage, allocation policy or gameplay.
See [stabilisation evidence](frontage-topology-v1-stabilisation-report.md).

Completion adds boundary-anchored open containment and authoritative local
contact continuation for large topology changes. It corrects frontage ownership
and failure scope without adding offensive behaviour, defensive AI or supply
mechanics. See the [completion report](frontage-topology-v1-completion-report.md).

- One authored frontline retains player intent while a separate committed
  effective frontage topology represents ordinary open fronts, inland closed
  contact cycles, and open containment terminating at playable-map boundaries.
  Stable component IDs, split/merge lineage, cyclic seams, exact endpoint anchors
  and defensive cohorts remain authoritative. Sealing anchors prove map absence
  using integer domain identities; present untraversable terrain is not a new
  boundary type. These components describe geometry, not supply isolation,
  encirclement penalties or surrender.
- Local control changes rebuild affected frontages; settled frontages perform no
  topology reconciliation. Runtime projection enumerates bounded neighbourhoods.
  Each ordered control change compares its six incident contacts. New contact
  inherits responsibility only when every removed contact was already owned by
  the order. An incomplete replacement falls back to the existing projector;
  unchanged neighbouring frontage is not acquired. Pending ownership history is
  separate from complete committed geometry. Discovery follows the accumulated
  frontier, while symmetric four-microhex continuity checks the old source against
  all descendants through a split. Original authored length is not a permanent
  limit on proven continuation; legacy/cold projection retains its safety leashes.
  Secondary open overlap clipping remains the conservative fallback alone.
- Existing main-front targets and HQ hysteresis are retained. Secondary components
  receive bounded local defensive cohorts and component-relative subordinate
  sectors through the existing friendly-only deployment engine. Unavailable
  strength can leave a component uncovered; manual and offensive ownership take
  priority. The topology milestone itself adds no pocket-reduction or defensive-counterattack AI.
- Offensive plans bind their primary component identity. Secondary contact cells
  cannot become automatic attack, advance or exploitation targets. Invalid primary
  continuation suspends safely; objectives, failed-contact history and breach depth
  do not migrate to pockets.
- A safe projected open source is preferred; otherwise deterministic endpoint
  continuity must select an unambiguous open descendant. Closed contact cannot
  become that source. Explicit source edits retain the primary ID while replacing
  geometry history with the new authored intent and clearing old secondary lineage.
- Validation rejects malformed independent secondary candidates in full while
  keeping valid main/other components. Invalid primary geometry fails the generation;
  inconsistent frontier, unsafe or ambiguous continuation requires safe fallback
  or whole-order unresolved state. Policy, owner/reference and identity failures
  cannot be bypassed by historical geometry.
- Rendering and hit testing consume complete component generations. Pending and
  paused states retain the previous complete presentation; a conversion failure
  retains the whole prior batch. Committed primary failure uses authored warning
  geometry. Closed loops have shared seam joins and no artificial endpoint marks;
  boundary-anchored open components render/hit only actual contact, with no
  fabricated closure along the external map edge.
  Bracket keys cycle local highlights and any component selects its authored order.
- Inspector and F3/F4 diagnostics expose boundary identity, typed projection,
  continuation and component rejection reasons, and passive work counts. Stable
  FormationId/capabilities, effective operational membership and UnitIds remain the
  authority boundary for future ad-hoc groups. No formation creation, networking,
  persistence, supply, surrender or new combat resolution is implemented.

See [architecture](architecture.md#effective-frontage-topology) and the
[verification report](frontage-topology-v1-report.md).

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
- A deterministic provisional scenario per faction with three independent standard nine-Battalion Infantry Divisions, a four-Battalion independent Brigade and a three-Battalion independent Regiment. These five root formations own physical HQs, giving thirty-four combat Battalions and five HQs per faction. No Force, Army or Corps grouping or HQ is pre-created. Player commands create Corps or form an Army with required Corps before higher-command operational intent is assigned.
- Contiguous canonical formation records, private dense parent/child caches, stable-ID lookup, deterministic hierarchy traversal, a UnitId-to-leaf index, and no pointer graph or Bevy types.
- A central serializable structural policy with provisional regiment, brigade, and division limits; comprehensive ID, parent, cycle, faction, unit, HQ, display-slot, and structure validation.
- A serializable independent-command capability separate from formation echelon, plus validated operational assignments with inclusive effective/expiry ticks, unique active parentage, deterministic resolution, and preserved administrative membership. One narrow transactional `CreateCorps` command accepts canonical sorted stable formation IDs, allocates a stable runtime Corps plus its own stable physical HQ `UnitId`, prefers a deterministic friendly traversable capacity-safe rear coordinate in the Corps band, falls back to stable subordinate-HQ centrality when no boundary/rear candidate exists, and makes the selected formations direct operational children without changing their administrative parents or consuming their HQs. Rejections leave no leaked formation, HQ, assignment, or card.
- Fifteen-minute integer travel ticks, provisional terrain/elevation entry costs, deterministic Dijkstra route planning, and stable reachable-area queries with an explicit 24-game-hour horizon.
- A Bevy 0.19 application window titled `Project Echelon`, with the development title isolated from crate and format identifiers.
- A synthetic radius-10 map containing 331 aligned flat-top micro-hex columns.
- `ech_app` conversion of authoritative integer elevation units into visual world heights, with simple plains, hills, and mountains materials.
- A reusable column mesh, ambient and directional lighting, and an angled orthographic camera that frames the map.
- A configurable operational-camera controller with camera-relative keyboard pan, wheel zoom, keyboard yaw, immediate keyboard pitch with a degree readout, middle-mouse drag, reset, bounded spatial settings, and safety clamps, including an effective floor at least 0.5 world units above the maximum synthetic terrain height.
- Height-aware mouse hover and left-click selection using a Bevy cursor ray, a bounded authoritative-map candidate corridor, and raised hex-top intersection tests.
- Lightweight blue/red provisional counters derived from authoritative OOB relationships. Enlarged Infantry Battalions place `II` inside the central X; physical Regiment, Brigade, Division, and Corps HQs show geometric `HQ` with `III`, `X`, `XX`, and `XXX`. Runtime authoritative HQs are reconciled into presentation after startup. A same-faction stack prioritises the selected formation's HQ as its representative and exposes all stable occupants through a client-local tray.
- Distinct hover and selected material highlights plus development coordinate, synthetic-elevation, and selected-unit overlays.
- Presentation-only hover and deterministic sorted multi-unit selection state; combat-unit clicks use occupancy, Shift toggles compatible units, and a single independently commandable map-HQ click selects its formation without bulk-selecting units. A second click on the remembered same stacked HQ within fixed client-local time/distance thresholds selects effective operational combat descendants through the same helper as `Select combat units`. Ordinary Ctrl-HQ clicks toggle eligible formation multi-selection outside Corps-line assignment context.
- Cached command and detailed OOB projections with deterministic flattened rows, viewport slicing, separate Ctrl-based independently commandable formation multi-selection, explicit descendant-unit selection, independent HQ selection, `O` visibility control, and pointer-input consumption. Canonicalisation retains a selected ancestor and removes redundant selected administrative/current-operational descendants before Corps creation.
- A change-driven themed inspector, contextual interactive-button toolbar, persistent bottom command cards for runtime-created Corps, and `F3` development overlay; the inspector summarizes organic, attached, detached, idle, moving, and blocked units, reuses a neutral portrait placeholder, and updates authoritative Strength/Organisation bars without making presentation state authoritative.
- Contextual None-mode right-click advance-to orders plus optional explicit `Move` and `Attack` modes. For combat units, None submits a geographic `DestinationIntent` without classifying cursor-time occupancy; an accepted normal right-click replaces the remaining durable destination queue and Shift-right-click appends. A Battalion Shift command overrides a defensive frontline-owned leg instead of copying its friendly deployment target into the advance queue. Authoritative current state determines a peaceful leg or contact when processed. Move retains preview and move-only ordering, while Attack retains adjacent attack preview/rejection and attack-only ordering through the same combat implementation used at destination contact. HQs remain friendly-only Move units and cannot initiate Attack. Persistent route layers show only executable movement plus the ultimate destination, not a promised route beyond contact.
- A shared managed generated-mesh lifecycle for movement, combat, command relationships, and frontlines: empty builders upload nothing, first valid geometry creates one entity/handle, valid updates replace that asset in place, and later empty geometry hides the stable entity.
- Client-local pinnable combat details with three-real-second unpinned completed-result retention, plus change-driven stack, selection, formation, and combat-participant readiness summaries.
- Minimal deterministic territorial control and stable formation-owned frontline orders with separate authored reference intent and exact derived effective boundaries, bounded elastic local reprojection, focused per-order projection/deployment caches, drawing/edit/delete tools, full authored-chain unresolved warning rails, coverage, and batched geometry. An authoritative last-valid effective chain seeds the next local search, with a four-microhex local continuity limit. Exact contact replacement carries responsibility across successive generations and compares the former source with all descendants through a split. The legacy/cold projector retains its authored affinity, eight-microhex along-front endpoint leash and six-times-authored length leash; those limits do not permanently clip proven accumulated contact. Unchanged neighbouring frontage is not annexed. Focused dependencies combine the migrated effective corridor with an authored recovery region; distant control, occupancy, and ordinary unit movement remain irrelevant. Selecting a Corps-owned line focuses its owning Corps without stuffing descendant `UnitId`s into generic selection, while the selected-line context remains separately available when an eligible subordinate HQ is selected. The toolbar exposes the same stable participation toggle as `Assign to Front` or `Remove from Front`; Ctrl-clicking an eligible subordinate HQ is an optional shortcut to that command and repeated stacked shortcuts cycle stable `UnitId` order. The compact inspector lists assigned/unassigned children and derived sectors, while line hover identifies authored owner/echelon and the current direct-subordinate sector/operational command chain. All hover calculation is presentation-only. Sectors/weight/deployment use participants only, and removal releases only that line's claims/routes while preserving parentage and subordinate-authored lines.
- One explicit latest-selection UI context and an exclusive five-state None/Move/Attack/Frontline Draw/Frontline Edit map tool. None provides contextual right-click without preview; Move and Attack remain alternate explicit preview plus move-only/attack-only workflows. Corps-line Ctrl assignment input takes precedence over ordinary Ctrl formation multi-selection, and visible UI/frontline tools consume input before selection/contextual orders. All accepted gameplay commands share the deterministic next-boundary queue.
- One client-local `UiScaleContext` used by every manual panel, toolbar, OOB, inspector, bottom Corps card, stack-tray, drag-box, projected-marker, and detail hit region, keeping pointer behavior in the same authored UI coordinate space as responsive rendering.
- Presentation-only dotted command relationships. A selected/focused Corps links its own `XXX` HQ to direct effective Division, Brigade, and independently commandable Regiment HQs; non-Corps behavior retains reporting-Battalion links. Endpoint invalidation rebuilds only relevant geometry.
- Deterministic automatic HQ positioning through normal movement: Regiment/Brigade desired/acceptable bands `1–2`/`1–3`, Division `2–4`/`1–6`, and Corps `4–8`/`2–12` microhexes behind the relevant migrated effective line or Corps sector. Friendly/traversable/capacity/rear-side candidates use integer band/centrality/coordinate scoring and friendly-only reachability. Acceptable-band hysteresis preserves settled or still-valid active plans; small elastic changes that leave an HQ acceptable do not run the solver, while larger accumulated advance/retreat eventually schedules normal friendly-only relocation. A successful direct, append, or group-area manual HQ destination is preferred until it becomes neutral/hostile, invalid, unreachable, wrong-side, too close, or too far.
- A deterministic continuous simulation clock in `ech_sim` with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, integer-only Gregorian calendar conversion (including century leap-year rules), and a `GameState::advance_one_tick()` integration point for operational-boundary refresh, pending frontline reconciliation, indexed movement/destination-intent/combat work, post-combat intent resolution, and indexed recovery.
- Pause/resume, five selectable speeds (1/4/12/32/96 ticks per real second), a fixed-step integer-nanosecond accumulator, a per-frame catch-up cap, retained excess time with a 2-second ceiling, and a compact top-right clock interface with keyboard and click controls.
- Clock keyboard controls (`Space`, `Minus`, `Equal`, `Digit1`–`Digit5`) and clickable `[-] [Pause/Resume] [+]` / `1 2 3 4 5` controls, with the clock panel blocking map hover and selection beneath it.
- Separate authoritative APIs in `ech_sim` for explicit replace/append/clear/group Move and contextual single/group-area advance-to, with typed results. Every successful coordinate entry passes through one structured boundary that atomically validates and updates occupancy, coordinate, contact, and any permitted territorial capture.
- `MovementPlan` stores the current executable waypoint leg, integer edge progress, revision, status, and block reason. `DestinationIntent` separately stores the durable ordered geographic destination queue and active/waiting/terminal lifecycle. Reaching the current coordinate consumes it and activates the next queued destination. Completion consumes the queue; cancellation/failure clears every remaining entry while the typed terminal record remains in history. Separate rebuildable stable-`UnitId` active indexes alone drive fixed-tick work.
- Deterministic current-state destination planning stores only the peaceful prefix before first hostile occupancy. Hostile-controlled empty terrain remains legal capturable movement. Live contact submits the existing attack implementation once and waits; victory freshly plans the still-current destination from actual post-combat state and later continues any appended queue entries. Rejection, failure, cancellation, routing, defeat, or a permanently invalid or unrouteable continuation clears that remaining queue and ends the intent without repeating the combat. Temporary friendly stack-capacity blockage on an executable leg keeps its existing deterministic wait/retry behavior. Group-area allocation yields independent per-unit intents.
- A `ContactFrictionRule` (default 8 ticks = 2 game hours) applied once per edge when origin or destination is adjacent to a hostile unit, with edge durations fixed once an edge begins.
- An incremental `ContactIndex` in `GameState` maintaining hostile adjacency with `O(log n)` lookup and underflow-safe saturating counters.
- Reachability-band overlays at 12 hours (48 ticks, cyan) and 24 hours (96 ticks, amber), rendered as thin hex-ring quads with one batched mesh per band rebuilt only on change.
- One deterministic command seam in `ech_app`: toolbar, frontline keyboard/confirm, and map right-click/`H` producers run in explicit stable phases after the current authoritative update, then their queued gameplay commands apply in insertion order at the next frame boundary before fixed-step advancement. Pause and speed controls remain immediate client-local execution control.
- One indexed active combat per target, compatible command joins, six-bit attack axes, active/reserve participant records, deterministic reserve promotion, provisional integer multi-axis pressure, friendly-control-only retreat/defeat, and capacity-safe automatic advance through the shared entry boundary. A no-retreat `Defeated` result removes occupancy/on-map presentation while retaining the authoritative `Unit`, its OOB identity, and final coordinate; surrender and encirclement are not modelled.
- One clickable terrain-anchored marker per visible active combat, retained client-local combat details, bounded participant rows, derived progress, and batched one-arrow-per-axis presentation.
- Automated tests cover deterministic coordinate/map boundaries, OOB and current operational descendants, standard Division composition, formation multi-selection canonicalisation, transactional Corps creation, manoeuvre weighting and subordinate-sector allocation, occupancy and unified entry, indexed movement/destination-intent/combat/recovery work, movement-to-contact and post-combat outcomes, territorial capture, frontline projection/deployment/retry responsibility, active-tool command ownership, generated meshes, command-boundary ordering, and scaled UI hit regions. Native visual and pointer behavior remains a separate manual check.
- A successful `ech_mapgen` placeholder command with no GIS dependency.
- Reserved `assets/rules` and `assets/scenarios` directories.

## Offensive objectives and coordinated execution v2

- Frontline continuation seeds, geometry generations, committed projection results (including unresolved history), and projection revision stamps are authoritative and participate in `GameState` equality. The legacy elastic projector remains available alongside exact multi-component continuation. OOB invalidation preserves history; explicit source edits replace geometry history with the new intent while retaining the primary source ID. Subordinate-sector caches and counters remain disposable. Continuation records support serde without adding save/load or replication.
- One authoritative fixed objective per existing formation-owned frontline, with stable identity and serializable create/edit/delete commands. Geometry is an ordered open chain of at least two adjacent, non-repeated, in-map microhex centres. Those exact cells define the objective; hostile territory is allowed and tactical feasibility is untested.
- Capability-based owner validation reuses active formation/command-node rules across current echelons. Operational membership changes preserve identity and administrative parentage. Missing/inactive owners, capability loss and ownership mismatch block explicitly instead of transferring ownership. Source deletion removes the associated plan.
- Source frontage may migrate; objectives remain fixed until edited. Unresolved or pending source projection preserves the objective and suppresses direction preview; recovery restores it. Explicit source participants can receive deterministic weighted objective-cell preview ranges, never independent child plans.
- `Offensive Line` on the formation/frontline toolbar creates or selects. Offensive Draw/Edit modes support stroke drawing, confirm/cancel, fixed-objective hit testing and edit/delete/inspection. Diamond objectives, crossed warning markers and dashed direction arrows supplement colour. The inspector identifies lifecycle, owner, source, fixed objective, participant status counts and blocked reasons. Planned offers Execute/Edit/Delete; Active offers Pause/Cancel Execution; Paused offers legal Resume/Cancel Execution; Completed remains inspectable, editable and deletable.
- Planned authoring/query operations have no movement, contact, combat, capture, defensive assignment or HQ effects and perform no pathfinding. Deleting an executing plan first releases its owned actions. UI preview caches and inspector text remain client-local. Regressions cover continuation/recovery, geometry, capabilities, membership, complete execution-state equality, source cleanup, headless UI and stable meshes.
- Explicit serializable `SetOffensiveExecution` commands implement Planned/Active/Paused/Completed lifecycle. Cancel Execution retains the authored objective and returns to Planned; deleting remains separate. Active/Paused editing requires cancellation. Activation claims control immediately and begins movement/contact on an authoritative tick.
- Eligible participants are a stable snapshot of organised combat Battalions actually assigned to the effective source front, including those still deploying. Source order/stack slot/UnitId order maps to contiguous objective responsibilities; endpoint pairing minimises integer displacement. Actual participating counts carry asymmetric strength; there are no implicit subordinate plans or echelon-specific executors.
- Each participant retains a fixed allowed lane made of exact initial-position-to-source and source-to-objective centre lines. Primary movement/contact route search remains restricted to these cells; adjacent Support participants may fight from one cell beside their lane without moving into the target. No lateral detour, distant pocket pursuit, tactical optimiser or guarantee of a route is provided. Every authored objective cell becoming friendly controlled completes execution and releases control while retaining the plan.
- Authoritative OffensivePlan provenance on movement and destination intent separates manual orders, defensive deployment and offensive control. Defensive automation waits for actively controlled participants; HQ positioning remains unchanged and friendly-only. Accepted manual Move/Advance and complete Shift queues override automation, which reconsiders after the manual queue exhausts. Shift does not inherit an offensive automatic goal. Existing engagement admission still rejects replacement movement during combat; Pause first withdraws plan-owned attackers when manual repositioning is needed.
- Pause/cancel/delete/completion remove only the matching plan's automatic orders and attacking participation. Other shared-combat participants and manual queues survive. A combat with no remaining attackers uses existing cancellation/finalisation. Shared-combat rejoin retains one current admission per UnitId. Failed/cancelled/rejected offensive contact, including a routed-only hostile blocker rejected by existing combat eligibility, latches the target against all plan participants and requires Pause/Resume to retry; impossible local routes stall and use focused relevant-event retries.
- Rejected explicit Attack requests preserve existing destination queues and offensive shared-combat ownership; in a partially accepted batch only admitted attackers replace their intents. Pause/Cancel/removal can still release every plan-owned participant after a rejected request.
- Committed unresolved source or owner/capability failure suspends Active into Paused; automatic actions stop and the fixed objective/allocation survive. Source recovery restores preview but requires explicit Resume. Membership loss and defeat remove snapshot participants permanently, with no silent transfer or new attachments. Cancel/Execute deliberately allocates a new snapshot.
- Execution history, posture, local roles/estimates/reasons, failed-contact coordinates, retry inputs, fixed lanes and stable controller/pending indexes are authoritative and deterministic. No hover/inspector/render timing enters authority. Tests cover current capable owners, lifecycle, source migration/recovery, asymmetric allocation, manual/defensive priority, legal contact/victory, shared combat cleanup, defeat, bounded stalls, idle pathfinding and unrelated-plan isolation.
- Advanced battle-plan AI, ad-hoc formation mechanics, networking, save/load and replay remain excluded. Native drawing, scaled pointer interaction, visual overlap and sustained gameplay require manual verification; automated tests do not replace them.

- Serializable SetOffensivePosture commands select Cautious/Balanced/Aggressive, default Balanced. Version-two code-owned odds, Organisation, commitment, group-size and exposure thresholds are documented in `assets/rules/README.md`; they are selection choices, not combat bonuses.
- Formation planning groups legal neighbouring Battalions into existing shared combat. Hold retains frontage, Attack is the primary or a peaceful local advance, and Support fights with existing SupportOnly victory behaviour. Supporters stay at their origins after victory. The V3 extension below adds a separate operational reserve pool; combat reserves retain their existing meaning.
- The faction-aware EnemyStrengthEstimate boundary temporarily observes current defenders because visibility/intelligence is absent. Friendly estimates reuse combat Strength scaling, active/per-axis limits and multi-axis pressure. Organisation gates readiness; terrain keeps existing movement effects. Estimates select attacks; actual combat remains unchanged.
- One approved adjacent movement step, won combat or unexpected new contact returns to formation planning. Local friendly rear connection, shoulders and organised peers produce Supported/Exposed/DangerouslyExposed/Disconnected decisions. Aggressive permits an isolated step only within two cells of the source; deeper unsupported tendrils hold under every posture. No global search, supply tracing or encirclement analysis is added.
- Relevant commands, local control/occupancy/combat, source/membership and posture Organisation thresholds wake planning. Authoritative post-commit input memory suppresses identical route searches, actions and revisions. Distant combats and hover/tooltip/inspector polling do not replan. Newly friendly geometry improves local ordinary coordination; V3 additionally retains bounded breach and exploitation states.
- Nearby nonparticipant readiness recovery notifies local offensive dependencies when organised status changes, so newly available cohesion support or defenders are reconsidered. Distant recovery and unchanged input values do not cause planning churn.
- Capabilities/effective membership allow future ad-hoc owners without echelon-specific branches. Pure-Rust deterministic commands and state preserve multiplayer compatibility without networking, saves or replay. A 500-tick clone/cached-rebuild regression supplements serialization, posture, roles, cohesion and shared-combat tests.
- Distinct geometric posture icons have named explanatory tooltips and a current-choice underline. The inspector reports posture, Hold/Attack/Support counts, failed contacts and planner revision. Native UI interaction remains a manual check.

## Sustained V2 stabilisation

- Disposable runtime work counters and F3 interval diagnostics measure planner, route, projection, reconciliation and HQ work. Sustained 25-participant Cautious/Balanced fixtures cover 600 ticks, local combats, capture, failed/held contacts and subsequent settled periods; work bounds use counts rather than wall-clock pass thresholds.
- Planner invalidation compares consumed integer combat power, participation/axes and readiness rather than every scheduled combat revision or raw attrition point. Unchanged local route proposals are retained without pulling distant participants across frontage. Posture thresholds and the greedy coordinated-attack rules remain unchanged.
- Projection reuses exact midpoint-distance calculations across overlapping candidate paths without changing legal-chain validation, continuity limits or ranking.
- Complete current-generation frontend geometry shares raised-terrain joins before sector splitting. Rails, caps, teeth and hit tests use the same batch; no partial conversion or previous-generation fragments are published. Pending projection retains the previous complete committed presentation until the authoritative commit, without speculative replacement sectors or markers. Authoritative unresolved semantics and operational overlay hierarchy remain intact.
- Typed read-only HQ diagnostics explain current responsibility generation, hysteresis, manual placement and unavailable destinations. Accumulated movement, asymmetric wings and manual override expiry follow existing friendly-only rules. Settled HQs perform no reservation scan, solver work or destination churn.
- Selected offensive inspection explains actual retained Hold decisions, including estimated ratio versus posture threshold. F3 adds work and selected-HQ detail. Diagnostic polling never runs simulation solvers.
- Native performance, pointer/render appearance during combat and sustained play remain separate manual checks. The stabilisation itself retained V2 gameplay; V3 extends it only as described below.

## Offensive execution v3 foundation

- Authoritative operational reserve policies None/Auto/10/20/30 percent and exploitation None/Limited. Auto follows Cautious/Balanced/Aggressive at 30/20/10 percent, integer floor, leaving one eligible participant forward. New plans default to Auto and None exploitation; explicit None/None retains the V2 all-forward path.
- Stable selected reserve IDs and typed Reserve roles remain in the original execution and effective responsibility. Selection retains valid identities, respects manual queues/readiness/engagement and never absorbs later members. Reserves already in a valid friendly position within three cells of their frontage stay there; no rear-area staging solver or hostile staging movement is added. Material displacement can reselect locally suitable participants.
- Actual plan-owned forward captures retain LocalSuccess/Candidate/Secured/Exploitable records, clipped to a radius-four fixed responsibility ribbon. Only combat advance can qualify beyond LocalSuccess. Surviving readiness, current friendly capture, legal forward continuation, friendly source connection and posture-dependent shoulders/support govern classification. At most four local records are retained.
- Limited first permits a local shoulder-securing step for an unsafe breach, then commits up to one/two/three same-responsibility reserves by posture. Existing commitments have priority. The original breach and immutable envelope bound exploitation to two microhexes toward the authored objective; reserve captures and reactivation cannot reset that limit. None keeps reserves withheld and performs ordinary V2 coordination only.
- Normal adjacent attack admission, estimation, shared combat, SupportOnly behavior, movement and capture remain authoritative. Temporary commitment saturation waits. Failure/unsafe connection/depth/source/manual/member/lifecycle transitions stop matching actions with typed reasons and preserve shared-combat index integrity. A neighbouring breach never clears a failed frontal contact latch.
- Local consumed-input equality suppresses reserve/breach/exploitation work in settled intervals. New work counters and selected-plan diagnostics are read-only observations. Stable identities, responsibility snapshots, integer rules and authoritative historical inputs preserve multiplayer and future ad-hoc compatibility without networking or formation creation.
- Both Front Line and Offensive Line use the same pure-Rust exact-identity loop erasure during provisional drawing. Retracing removes the suffix, `A-B-C-D-E-F-C` becomes `A-B-C`, and drawing continues from C. Confirm submits canonical geometry; cancel preserves the original. Effective projection and final authoritative validators remain separate and unchanged.
- No deep pursuit, strategic analysis, encirclement/pocket logic, broader counterattack AI, new combat/retreat rules, reconnaissance overhaul, supply, save/load or replay is implemented. Native pointer feel, compact UI appearance and sustained graphical responsiveness still require manual playtesting.

## V3 stabilisation and operational observation

Pending reconciliation retains complete committed effective presentation, including
while paused. Committed unresolved results retain authored warning semantics;
presentation continuity never unblocks authoritative planners. Atomic render/hit/
sector generations, failed-conversion retention and passive F3 visibility/cache
observations have deterministic headless regressions.

Selected-plan H/A/S/R/E highlights, named tooltips, paged breach/commitment details,
Select Reserve Cohort and Select Uncommitted Reserves are local observation/input
features. Cohort includes current reserve-selected commitments and retained halted
members; waiting selection excludes them. Generic stable-UnitId selection prepares
the input boundary for future ad-hoc commands without adding formations, parentage
changes or networking. The Balanced/20%/Limited 25-participant workload retains prior
work counts and settled behavior. See [the report](offensive-v3-stabilisation-report.md).

## Combat-index stabilization and compact commands

- Partial combat losses now publish terminal participant state and release its matching engagement together, even when the shared combat continues. Unrelated combat completion can no longer encounter the stale routed-participant index from an earlier pulse. Debug index validation remains enabled and reports the typed failure.
- Regressions cover Corps contacts across a frontage, a shared manual/offensive battle, partial attacking failure and continued deterministic ticks, plus Pause/Cancel, manual replacement rejection while engaged, participation removal, migration/unresolved suspension, defeat and partial defender/reserve losses. Failed offensive attacks still require explicit reactivation; no retry doctrine or new combat rule is added.
- Formation actions use compact geometric icons with named explanatory tooltips. Offensive lifecycle buttons use distinct Execute/Resume, Pause, Cancel Execution, Edit and Delete shapes. The stop icon preserves the objective; the bin deletes it. Active/Paused objectives still require cancellation before editing. Outlines, underlines and disabled slash markers supplement colour. Existing selection, inspector, map orders and hotkeys remain in place.
- Compact bar bounds share the existing UI scale conversion with pointer exclusion. Native pointer, tooltip readability, scaling and sustained Corps-offensive playtests remain required; automated headless UI tests and startup smoke tests do not replace them.

## Deferred and out of scope

- General runtime OOB editing, arbitrary operational reassignment, assignment of unrelated/non-direct formations to a line, runtime Army Group creation, arbitrary ad hoc command-group creation, Corps deletion/management, command effects/range, independent player support-attack orders, player withdrawal, joint ownership, advanced offensive/battle-plan automation beyond coordinated local execution v2, detailed frontage combat effects, smooth interpolation, alternating turns, zones of control, roads/rail, weather modifiers, objectives, equipment inventories, supply, AI, economics, technology, and diplomacy. Move-to-contact remains a per-unit/group-area execution primitive for explicit geographic destinations, composed by bounded local formation coordination without general operational/strategic AI. Selected-formation Corps/Army creation, mandatory Army-to-Corps delegation and direct-subordinate participation on a Corps's own line are implemented.
- Naval and air systems.
- GIS ingestion, real-world map imports, and map-generation output formats.
- Physics, a separate UI framework, and third-party picking plugins.
- Imported models, textures, trees, buildings, and post-processing.
- Detailed graphics, audio, networking, multiplayer, save formats, and final public branding.

## Current limitations

- Terrain classes, elevation, and traversability are authoritative synthetic demonstration data. Meshes, materials, lighting, and world-space elevation conversion remain presentation-only.
- The displayed map is synthetic, finite, and stationary. Its present tile set defines the playable boundary; the coordinate and macro lattices do not provide geographic boundary types such as coastlines.
- Pointer picking tests raised horizontal tile tops but not vertical column sides; a cursor over a visible side face may therefore produce no hit or select a top surface behind it.
- Contextual None-mode gives each selected combat unit a stable destination intent separate from its current movement plan and any combat. Normal accepted right-click replaces its remaining geographic queue; Shift appends, except that a defensive frontline-owned Battalion leg is overridden rather than promoted into the queue. Planning evaluates current authoritative state, commits only the peaceful prefix before first hostile occupancy, and treats hostile-controlled empty terrain as ordinary capturable entry. At live contact it creates or joins the existing indexed `CombatId` exactly once. Victory causes a fresh route search toward the still-current destination from the unit's actual coordinate, after which later appended destinations continue in order. Rejection, attacker failure, cancellation, routing, defeat, or a permanently invalid or unrouteable continuation clears the remaining queue, becomes terminal, and is not retried. Temporary friendly stack-capacity blockage on the current executable leg retains ordinary wait/retry behavior without replanning. Group-area commands allocate independently progressing per-unit intents. Explicit Move remains move-only and replaces destination intent; explicit Attack remains the compatible adjacent-only sorted-snapshot workflow through the same combat rules. HQ contextual/manual/automatic movement remains friendly-control-only and non-capturing; frontline deployment likewise remains friendly-only. Neither creates destination contact or attacks. Generic strategic rerouting, sophisticated battle-plan automation, and AI remain deferred; coordinated offensive execution uses restricted lanes, local estimates/roles and the same contact primitive.
- The 12h/24h reachability bands are informational only and belong to explicit Move. Explicit replacement and Shift-right-click append commands may target any reachable valid coordinate on the finite loaded map; a contextual destination intent instead owns its finite-map geographic objective and derives each legal leg when processed.
- Occupancy uses typed stack cost, load, and capacity. The provisional maximum is four same-faction stack points per micro hex; occupants are sorted by stable `UnitId`, hostile co-occupancy is forbidden, and both planning and edge completion check remaining capacity. One centred representative counter prioritises selected, primary, combat, HQ, then stable ID, with a black `load/capacity` badge on a pale backing. The tray exposes every stable occupant.
- OOB policy values and the Force/Army/Corps hierarchy are provisional scenario data. Each represented independently commandable Regiment/Brigade, Division, and Corps owns a distinct physical HQ; a runtime Corps allocates its own HQ and never borrows a subordinate command host. The starting Force owns its existing physical HQ directly. Army and Corps HQs appear only after successful runtime creation. Runtime Corps receive bottom cards and use the same capability-based toolbar/frontline path. Physical HQ automatic positioning is plausible rear movement only, not command range, bonuses, staff, radio, supply, or formation-derived combat effects.
- The contact-friction penalty (default 8 ticks) and hostile-adjacency index are provisional first-pass rules reused by retreat and advance; their constants and adjacency semantics may change when zones of control are designed.
- Territorial control is a separate ordered authoritative map keyed by every present coordinate; absent coordinates remain distinct from neutral control. The synthetic scenario uses a documented `q`-axis split. Focused control revision changes only when ownership actually changes, while ordinary movement, group movement, combat advance, and retreat report deterministic structured entry results.
- A frontline stores stable order/formation IDs, owning faction, creation metadata, and versioned sector intent: the player-authored directed reference chain plus exact canonical boundary-endpoint anchors. Effective geometry is a separate integer-only result over exact shared-edge connectivity and current control. Its authoritative last-valid seed lets the line migrate locally through successive coherent steps without rewriting authored geometry; explicit editing resets the seed to the new intent. The union of seed-local and authored-recovery dependency regions provides focused invalidation for both factions. Exact local contact continuation can preserve a valid open main and secondary components after the single-chain projector rejects a large split or authored-length limit. If both continuation and safe projection fail, the order remains intact, last valid history is retained only for recovery, deployment-derived state is released, and the full authored chain becomes a selectable warning rail. Owner/reference/policy invalidity, ambiguous primary and unsafe local jumps are not repaired with stale geometry. A resolved line never cold-jumps to authored geometry on its first seed-local failure; once unresolved is committed, a later authored-region invalidation may recover through the cold authored projection when that result is safe.
- Frontline deployment stores a stable manoeuvre roster, separate `UnitId` targets, and—for Corps lines—a sorted stable-`FormationId` participation set independent of operational attachment and reference geometry. Creation snapshots all then-eligible direct operational manoeuvre children; a later attachment stays unassigned until the player selects its HQ and uses `Assign to Front` (or the optional Ctrl-click shortcut). Only participants contribute represented manoeuvre-Battalion weight and receive contiguous integer-largest-remainder sectors. Migrated geometry preserves participant ordering and every still-legal target/route before pathfinding only displaced Units. Removing one participant releases its sector, Corps-line claims/routes, and pathfinding work without detaching it, deleting its own line, or moving its units elsewhere; re-adding deterministically repartitions. A participant leaving the Corps is pruned on focused membership reconciliation. Dependency indexes avoid idle retry/repartition work.
- `FrontLineCoverageLevel` remains roster-based and integer-only. Creating a Corps or toggling its line participation does not delete subordinate-authored lines. Separate authored orders may overlap, but each Battalion has one exclusive responsible order; deeper effective formation then lower stable order ID wins. The narrow direct-subordinate participation toggle is not joint authorship or general cross-formation assignment.
- Contextual buttons/cards, HQ click cadence, inspector focus, command lines, frontend assignment highlighting, drawing previews, generated meshes, and `UiScaleContext` are client-local. Authoritative commands carry stable `UnitId`, `FormationId`, order IDs, factions, booleans, append intent, and map coordinates through the existing deterministic queue; they never contain Bevy entities, UI nodes, pointer/screen data, mesh handles, dense indices, projected future routes, or future defender IDs. The geographic destination and lifecycle are authoritative; path/contact projections and active-work indexes are rebuildable derivatives of current state. A future authenticated host can reproduce Corps/HQ allocation, integer HQ scoring, participation, sector allocation, legal movement, contact, and post-combat continuation from stable state. Future supply/roads/communications may influence HQ destination ranking through a separate query boundary but add no supply fields to preferences, movement plans, destination intents, participation, or sector weights.
- Reachability-band outlines are presentation-only ring quads; their 12h/24h thresholds and the separate HQ desired/acceptable distance bands are code-owned defaults not yet scenario assets.
- The provisional `1935-01-01 00:00` epoch is a development default; a future scenario definition will supply the starting date and time without replacing the clock architecture.
- `ech_mapgen` reports that GIS generation is unimplemented and creates no files.
- Successful automated tests validate geometry and clock invariants but cannot replace visual inspection on every graphics driver and platform.

## V1.3 command/frontage stabilisation

HQ counters derive Regiment `III`, Brigade `X`, Division `XX`, Corps `XXX`, Army `XXXX` and Army Group `XXXXX` markers from authoritative formation kind; Army Group creation remains deferred. Selected Army/Corps overlays show delegated spans, boundaries and stable IDs, with separate DelegationGap and CoverageGap/Critical diagnostics. Explicit bounded sector reconsideration uses Corps summary power and local safety validation; Army never allocates individual Corps Battalions. Coherent reserve inspection exposes owner, state, available power and committed subordinate count.

Army ordinary delegation currently requires one resolved open component. Pending/unresolved/multi-component responsibility is labelled incomplete, and fallback relinquishment is respected. This work adds no continuous Army reinforcement transfer, strategic AI, combat bonus, new scenario units or per-tick global repartition. See [the completion report](command-presentation-frontage-v1.3.md).
