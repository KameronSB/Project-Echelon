# Rules assets

Reserved for Project Echelon rule definitions. The initial workspace contains no rule assets.

## Macro overview is presentation policy

Zoom-based Macro Unit Overview V1 introduces no simulation rule assets or
combat/AI tuning. Its 22/28-UI-pixel projected-size hysteresis, Auto/Macro/Micro
override, 24-badge limit and six-row breakdown pages are client-local settings
in `ech_app`. Terrain-only display changes tint visibility, not territorial
control or terrain classification.

Presence fractions are physical occupancy and current effective-membership
counts, not combat power, readiness or a reserve commitment target. A `6/9`
Division includes reserve Battalions, excludes HQs and off-map/removed units,
and counts each Battalion under one appropriate group. Hidden factions must
stay hidden and unknown denominators must not be inferred. Selection reuses
the OOB/inspector and cannot change a formation's authoritative command roster.
See the [overview guide](../../docs/zoom-macro-unit-overview-v1.md).

## Authoritative simulation rules

Frontage topology and containment allocation remain versioned code-owned rules in
`ech_sim`. Topology policy version two retains exact local contact ownership:
each authoritative control change compares its six incident contacts before and
after the change. New edges inherit component lineage only when all removed
contact was owned by that order; unchanged neighbouring contact is never annexed.
Pending replacements remain separate from the complete committed generation.
Source continuity compares the previous primary with all its descendants using
the existing four-microhex local limit. The four-cell discovery neighbourhood
follows the accumulated frontier rather than only the original authored line.
An open endpoint can record an exact `PlayableMap` absence witness; a present
untraversable tile is not such a boundary. Boundary-anchored containment stays
open and renders only real contact, with no artificial closing edge.

The secondary defensive budget is one quarter of eligible
manoeuvre strength, with one Battalion available when the roster has at least two;
the target is one Battalion per six frontage positions, bounded by availability.
Manual orders and active offensive cohorts are preserved. Geometry does not
depend on available staffing. Closed or boundary-anchored contact confers no
supply isolation, combat penalties, surrender or automated reduction. A safe
projected open source is preferred; otherwise deterministic endpoint continuity
must identify its open descendant. Secondary components cannot take the offensive
source or arbitrarily move the owning HQ away from its main responsibility.

Component validation rejects a malformed secondary candidate in full while
retaining independent valid candidates. Invalid primary geometry, inconsistent
frontier authority, or policy/identity failure still fails the order closed when
no safe projection remains. Rendering and hit testing share complete committed
generations, retaining the previous display while replacement is pending.
See the [completion report](../../docs/frontage-topology-v1-completion-report.md).

The standard prototype Infantry Division and Independent Infantry Brigade are
currently code-owned scenario conventions, with three standard Divisions per
faction in the playable prototype. A Division has three manoeuvre
Regiments of three manoeuvre Battalions; a Brigade has two manoeuvre Regiments
of two manoeuvre Battalions. Thus a Division has `3 × 3 = 9` manoeuvre
Battalions. Nine and four describe available manoeuvre
strength, not units that must remain permanently forward. Physical Regiment,
Brigade, Division, and Corps HQs never contribute to this count; support units
are not yet modelled. The authoritative effective-manoeuvre query works over
stable operational descendants, so frontage never hard-codes a formation size.

`HeadquartersPositioningPolicy` is also code-owned. Inclusive desired and
acceptable bands are Regiment/Brigade `1–2`/`1–3`, Division `2–4`/`1–6`, and
Corps `4–8`/`2–12` microhexes behind current responsibility. An independently
authored formation uses its effective line, a participating direct Corps
subordinate uses its derived sector, and the Corps uses the complete effective
line. Legal cells must be friendly, traversable, stack-safe, reachable, and
closer to the friendly edge than the opposing edge. Integer desired-band
penalty, summed friendly-edge distance, and stable coordinate order select the
first reachable candidate. The resulting HQ relocation is a normal movement
plan, never a teleport or combat move.

The wider acceptable bands provide hysteresis. A settled HQ or a plan toward a
still-acceptable destination is retained. A successful direct replacement,
append, or group-area HQ destination is preferred exactly while it remains
friendly, valid, rear-side, within the acceptable band, and reachable through
friendly control; otherwise it is discarded and the integer solver resumes.
All direct, append, group-area, and automatic HQ routes are friendly-only.
Focused geometry, participation, control, or membership changes enqueue only
relevant formations, and an unchanged rebuilt projection enqueues none, so
settled fronts are not rescored every tick. Supply, roads, radio range, command
bonuses, and staff quality are not inputs; they may later enter through a
separate policy/query boundary.

Contextual combat-unit right-click uses a durable ordered geographic-destination
queue. An accepted normal right-click replaces its remaining entries; Shift
appends. Shift can carry remaining player-authored direct/group Move waypoints,
but a Battalion's defensive `FrontLineDeployment` leg is overridden and never
promoted into an advance objective. Contact pauses the current entry and victory
freshly plans it from actual post-combat state before later entries continue.
Completion consumes the queue, while cancellation or failure clears all
remaining entries and retains a typed terminal history record. These are
explicit per-unit/group-area destinations, not offensive-line following,
formation planning, or AI.

Frontline projection, defensive deployment, explicit Corps-line participation,
retry dependencies, responsibility priority, sector partitioning, and coverage
thresholds are versioned code-owned rules. A Corps order stores sorted stable
participant `FormationId`s separately from operational attachment and geometry.
Creation snapshots all then-eligible direct Divisions, Brigades, and independent
Regiments; a later attachment remains line-unassigned until an explicit
participation command. Removing a participant releases its Corps-line sector,
claims, dependencies, and owned routes without detaching or moving it, while a
formation that leaves the Corps is pruned deterministically.

The presentation exposes that same participation command through the reliable
`Assign to Front` / `Remove from Front` button and an optional Ctrl-click HQ
shortcut. Neither path changes the participation rules or creates a second
relationship.

One Corps-authored line is divided only among participants through integer
largest remainder, weighted by effective manoeuvre-Battalion counts and tied by
stable operational order then `FormationId`. Zero-length sectors are reserve
participants; unassigned formations receive no sector or weight. Represented
weight includes combat-capable, positive-Strength, non-defeated Battalion
leaves and ignores Organisation plus Active/Routed state. Empty frontage makes
every participant reserve; non-empty frontage with zero total represented
strength is typed unavailable. Authored frontline reference intent remains
separate from its derived effective current-boundary projection. Projection
policy version two retains an authoritative last-valid effective seed and
permits at most four microhexes of local migration per reprojection. The next
chain must preserve connected continuity, start/end responsibility, stable
ordering, authored affinity, an eight-microhex authored along-front endpoint
leash, and the six-times-authored length leash on the legacy/cold projection
path. Proven contact continuation uses the complete descendant geometry and
rebases after each commit; the original authored length does not clip accumulated
owned contact. If a contact replacement crosses an unowned endpoint, continuation
cannot grant it and the existing projection policy must resolve responsibility.
The fallback alone clips secondary open candidates to their prior-overlap span.
Perpendicular advance/retreat may accumulate while neighbouring unchanged
contact remains unowned. Focused
dependencies are the union of the valid-seed corridor and authored recovery
region; distant control, occupancy, and unit movement do not reproject the
line. A committed unresolved result retains the seed only for a later focused retry,
releases all deployment-derived state, and uses the full authored chain as a
selectable warning rail, never as effective frontage. Participation revision,
effective-geometry generation, and exact participant/manoeuvre signatures
prevent unrelated movement or membership from repartitioning. Transient deployment
failures subscribe to focused occupancy, reservation, readiness, combat,
membership, order, and control changes. An unresolved order retains intent but
releases deployment claims. Destination-intent move-to-contact uses code-owned
deterministic rules rather than rule assets; supply and offensive-plan modifiers
remain absent.

A routed target occupant with no legal adjacent friendly-controlled,
capacity-safe retreat is marked `Defeated`. It leaves occupancy, contact, and
on-map presentation, but its authoritative `Unit`, OOB relationship, and final
coordinate remain available as history. This prototype result is neither a
surrender nor an encirclement rule; those systems are absent.

## Offensive planner policy version 2

Tuning remains code-owned in `OffensivePosture::rules()` / `OffensivePlannerRules`,
like combat and defensive deployment. No runtime rule-asset loader is introduced.
All thresholds use integer percentages, stable ordering and authoritative ticks.

| Posture | Required attack / defence | Minimum Organisation / maximum | Commitment ceiling | New attackers per local selection | Exposure accepted |
|---|---:|---:|---:|---:|---|
| Cautious | 175% | 60% | 50% | 3 | Supported |
| Balanced (default) | 120% | 40% | 75% | 4 | Supported, Exposed |
| Aggressive | 85% | 25% | 100% | 6 | Also DangerouslyExposed within two cells of source |

Commitment rounds upward over non-removed snapshot participants and includes
current automatic actions. Lowering posture does not withdraw ongoing attacks
or alter manual queues. These are planner choices, not damage modifiers.
Aggressive rejects impossible movement and ineffective odds.

Friendly power reuses actual Strength-scaled aggregation, active-slot/per-axis
admission and `CombatRules::multi_axis_bonus`. A full Battalion has attack 12 and
defence 10. Two full attackers on two axes estimate 26 attack; three estimate 39.
Reserves add no immediate power. Organisation gates readiness separately.
Terrain affects route cost/traversability; combat has no terrain power modifier.
The faction-aware enemy adapter temporarily observes actual target defenders
because visibility/intelligence is absent. Future observations can replace the
adapter. Estimates select attacks; actual combat still uses its existing rules.

A primary follows its allocated lane. Supporters must be adjacent to its target,
within one cell of their own lane, and within two cells of its source anchor.
Hold issues no automatic order. Support uses existing SupportOnly victory intent
and stays at its origin after victory. Fixed objectives and original frontage
order remain. One approved adjacent step or won contact returns to formation
planning before further advance.

Forward entry needs a friendly origin and a friendly neighbour closer to the
source. Friendly destinations/connected first steps are Supported. Beyond that,
two other friendly target neighbours are Supported shoulders; one shoulder or
another organised friendly Battalion at/adjacent to the origin is Exposed.
With neither it is DangerouslyExposed, permitted only for Aggressive and only
within two cells of the source. Disconnected/deeper unsupported projections
always hold. This examines local neighbours, not supply, pockets or salients.

Exact last inputs and failed-contact coordinates are authoritative history.
Relevant commands, source/membership, local movement/combat/control/occupancy
and Organisation-threshold changes wake planning. Nearby nonparticipants also
notify local dependencies when recovery changes organised readiness, because
that can change cohesion support or estimated defence. Unchanged inputs cause no new
revision, route search or intent. Failed contacts need explicit Pause/Resume or
Cancel/Execute; posture, recovery and previously holding units cannot bypass
this latch. Manual queues retain full priority. An explicit Attack replaces
only admitted attackers' intents; rejected units retain their orders and combat
ownership for later lifecycle cleanup. Capability/effective-membership
boundaries support future ad-hoc owners. Pure-Rust deterministic state/commands
preserve future multiplayer compatibility without networking. Version 3 below adds formation operational reserves and shallow exploitation.
Counterattack/encirclement AI and reconnaissance remain deferred.

## Stabilisation observations and unchanged policy

Posture odds, Organisation, commitment, group limits and exposure rules remain
unchanged. Planner retry signatures use exact existing integer combat power and
participation state; scheduling a later combat pulse alone is not a changed
attack opportunity. Recovery wakes participant planning on posture-threshold
crossings and local support observers when organised state changes. A retained
local route proposal can be reused only with identical complete route inputs.

Frontline projection now shares exact distance calculations among overlapping
candidate paths. This changes computation cost, not deviation, continuity,
authored responsibility, safety limits or tie-breaking. Shared presentation
corners make connected authoritative rails remain connected over raised terrain.
Pending reconciliation shows an authored warning rail until the simulation
commits the next effective generation; the frontend never predicts that generation.

HQ acceptable-band distance is measured to the nearest responsible friendly
edge, with the existing rear-side legality check. Desired-destination scoring
also uses summed distance for centrality. A stationary wing can therefore keep
a Corps HQ within hysteresis while an advancing subordinate HQ moves. Manual
placement is respected while acceptable and reachable; it expires under the
existing rules when accumulated displacement or control makes it unacceptable.
Read-only diagnostics explain Stay/Move, pending/unresolved responsibility and
no legal/no reachable friendly destination without issuing orders.

## Offensive operational policy version 3

The version-two attack odds, minimum Organisation, commitment ceiling, local
group size, combat arithmetic and ordinary exposure rules are unchanged.
`OffensivePosture::operational_rules()` owns the added integer tuning:

| Rule | Cautious | Balanced | Aggressive |
| --- | ---: | ---: | ---: |
| Auto operational reserve percent | 30 | 20 | 10 |
| Maximum committed reserves per breach | 1 | 2 | 3 |
| Friendly shoulders securing a breach | 2 | 1 | 1 |
| Organised local support can substitute | No | Yes | Yes |
| Unsupported but connected temporary depth | None | None | 1 cell |

Explicit reserve policies are None, 10, 20 and 30 percent; Auto is the default.
The target is `floor(eligible * percent / 100)`, capped to leave at least one
eligible nonreserve participant. Twenty-five eligible Battalions therefore
produce Auto targets 7/5/2; explicit 10/20/30 produce 2/5/7. Small formations may
have no reserve. Removed/failed, unorganised and manually controlled units do
not contribute to this pool. A requested pool can be underfilled when too few
idle, unengaged, friendly local participants are available. Stable existing
choices precede Organisation, frontage order and ID for filling vacancies.

All postures use three-cell reserve proximity, a radius-four local responsibility
ribbon, at most four retained breaches, and a two-cell maximum exploitation depth.
Reserves remain in an already acceptable friendly position; there is no automatic
rear staging route. Operational reserves are distinct from existing per-combat
capacity reserves, and do not create a formation or combat bonus.

Exploitation defaults to None. Limited requires actual offensive combat-advance
provenance, a still-friendly capture, surviving ready captor, traversable local
forward continuation outside failed contacts, and a friendly local route back to
the current committed source frontage. A friendly rear neighbour anchors that
connection. Shoulders are friendly non-rear adjacent cells no deeper toward the
objective; support is organised same-responsibility presence at/adjacent to the
cell. An unsafe candidate first offers its available captor an adjacent lateral
shoulder step under existing odds/commitment rules. Reserves wait for security.

Committed reserves belong to one original breach and immutable responsibility
and approach/forward envelope. Friendly approach precedes adjacent forward steps.
Forward exploitation cannot exceed two cells from the original capture; friendly
approach may begin farther back within the fixed local ribbon. Units cannot
retarget distant gaps,
reset depth through later captures, or ignore the ordinary commitment ceiling.
No budget means wait. Lost connection, unsafe shoulders, insufficient readiness,
failed contact, depth/objective limits and lifecycle changes have typed halt or
release reasons. Failed frontal contacts remain latched until explicit
reactivation even when a neighbouring breakthrough succeeds. Reactivation never
resets the original exploitation depth or envelope.

Selection, breach records and consumed retry inputs are authoritative history.
Work counters are disposable observations. Commands, not UI strings or wall
clocks, change policies. Exact local inputs gate further solver work. Provisional
line loop erasure operates on exact authoring identities only and never relaxes
committed frontline projection or authoritative command validators.

A Battalion receives at most one breach commitment per execution. Halted
commitments can resume on their original envelope/depth through explicit
Pause/Resume; the consumed failed-intent revision is acknowledged so an old
terminal failure is not mistaken for a new contact failure. Released commitments
(manual override, policy disable or removal) retain history, return to ordinary
coordination when eligible, and are excluded from selecting a new reserve pool.
Cancel/Execute starts a fresh execution. This prevents policy toggles or manual
movement from silently resetting the limited-depth budget.

## V3 stabilisation observer boundary

No reserve percentages, staging distance, commitment limits, combat arithmetic or
exploitation depth changed. Historical frontline presentation stays visible while
current geometry is pending; it never authorises deployment/offensive decisions.
Committed unresolved results retain warning and blocking semantics.

Breach availability and typed last commitment-admission observations are passive
reads of existing simulation work. Eligible/attempted counts explain no reserve,
per-breach limits, unsecured breach, disabled exploitation, failed friendly approach
or successful commitment. They never enter retry inputs or planner revisions.
Inspector/F3 reads do not search paths or evaluate security. Highlight and reserve
cohort/waiting selection change only local UI state, with no order or parentage
mutation. See the V3 stabilisation report for exact selection semantics.
