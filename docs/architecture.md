# Architecture

## Formation Designer V2

The [current editor](formation-designer-v2.md) and simulation share a single
organisational validator and [establishment catalogue](formation-designer-v2-establishments.md).
Draft previews permit incomplete commands. Publication enforces completeness
and checks the resulting tree after every expansion or replacement. A direct
Division specialist spends a support slot. Other direct Battalions and child
commands spend combat columns. An organic role is derived from the current
roster, including both Regiments in a nested Brigade. Effective attachments,
battle groups, live command authority and physical appointments stay separate.

Full-strength quotes draw from the same ranks and production families used
for future issue. Each central pool belongs to one HQ. Distributed shares
use stable direct recipients. A support or group quote is a view of those
costs. A future recruitment command must pin the owned revision and fund
the entire bill atomically. No recruitment or deployed conversion is implemented.

The V21 equipment envelope still carries V20 designs. A V1-only library
retains its original bytes and rules tag. A library containing V2 uses tag
2. Each V2 revision sets bit 31 in its encoded version, outside the 4,096
revision budget. Public keys keep their ordinary versions. Decoding checks
the envelope against the records, revalidates and reprices each revision
under its own rules. Only explicit Convert can append a V2 successor to a
legacy history. Reads never rewrite deployments or historical prices.

The session keeps the draft and search local. An early geometry check
gates the OOB under the window. Captured pointer and text gestures stay in
the UI while the clock, camera and ordinary commands remain independent.
The library caches matching keys by owner, revision and query. The editor
retains its panes and refreshes changed content on edits or navigation.
The command receipt for a save is independent of subsequent map orders.
See the [verification record](evidence/formation-designer-v2/README.md).

## Production and Formation UX V1.1

[Production and Templates](production-formation-ux-v1-1.md) share the national
strip and presentation primitives. The left dock keeps the map visible.
The V1.1 library and draft editor used a centred popup. In V2 only the
production workspace retains this session guard. The clock indicator reflects it
without overwriting the chosen speed or pause state. The command boundary
continues to accept explicit production and template transactions.

The production view keeps cumulative factory targets separate from stable
line identity. It updates allocation slots and quantities on command results
and rebuilds the visible window on structural changes. The library retains a
country and revision keyed list of matching template keys. The query and
draft are local to the session. Each editor pane reads the same draft and
quoted establishment. A change to the selected group can rebuild its grid
without pricing the formation or recreating the type palette. See the
[acceptance record](evidence/production-formation-ux-v1-1/README.md).

## Equipment and Production V1

[Equipment and Production](equipment-production-v1.md) extends country supply production
with finite steel, line commitments, operating efficiency and national stocks.
The authoritative [establishment](equipment-establishments-v1.md) belongs to physical
custodians. Country commands change industrial commitments and standing
equipment priorities. Each completed hour settles production, publishes supply
connectivity and allocates to eligible custodians. Planner estimates and
combat share the resulting equipment limits. The V21 envelope retains V20
templates and earlier rules without converting historical sessions.

## Formation Designer V1

[Templates](formation-template-architecture-v1.md) and [company prices](formation-designer-support.md)
belong to `ech_sim`. The editor owns a disposable, potentially incomplete
draft. Its command tree uses design-local slot IDs. Current command,
administrative hierarchy, attachments and personnel accounts belong to
physical instances. A publication has no deployment path in V1.

The session supplies a trusted country to `ChangeTemplate`. A create, edit
or duplicate appends a validated immutable record to that country's
library. Previous versions keep their own summary. The allocator is
derived from the append-only history. The host rejects a new country
registry after publication, including at tick zero. Draft changes reprice
only the open design. The modal suspends play systems while leaving the
ordinary command boundary available. Closing, switching sides and
replacing the session respect separate client and simulation lifetimes.

An optional V20 envelope carries design rules version one, the applicable
pre-designer version and its payload, the ordered library and explicit
artillery targets. V20 adds one layer and forbids nested V20 data. Empty
libraries without targets use the original writer. Loading checks the
canonical bytes of both layers, owner and history continuity, hierarchy,
material and battle references. Derived summaries and the selected-guns
reverse index rebuild on load. Older data needs no light anti-tank
migration. No command may create a deployed unit by editing a version.

### Battle input and simulation

The client resolves marker hits ahead of projected counters using the
same screen regions as drawing. Panel gestures retain priority through
release. With only artillery selected, a contextual right-click targets
an active battle by stable ID. `AssignArtillery` checks the gun's authority,
physical status, command reach, range, policy and side slots before
replacing a request. The request is distinct from a live support commitment.
It precedes ordinary policy ordering for that battle and excludes the gun
from other battles. The exchange still validates actual participants and
charges ammunition. The estimator observes the same explicit priority and
target restriction. No presentation action produces combat power.

Player Halt uses the country-bound `ClearMovementPlan` path for explicit
country sessions. It removes active and reserve attackers through the
existing withdrawal path, keeps unrelated participants and retains a
manual hold. Internal queue maintenance and Resume plan do not acquire
that hold. A defender cannot escape through this command. See the
[walkthroughs and native evidence](formation-designer-v1.md).

The [movement measurements](evidence/formation-designer-v1/headless.md)
cover two disposable accelerators. Exact-key adjacency counts do not
depend on bucket order. Tick changes feed sorted depth batches directly.
Recovery within a readiness band still updates visible progress, checks
policy thresholds and notifies reserves. Neither optimisation uses a
company or iterates over saved designs.

## Combat Support V2

The [nine exercises](combat-support-v2.md) use the same Northern Italy V3
map, country commands and Free Play save identity as the original sandbox.
The optional roster adds two specialist Regiments per side alongside
artillery and places light armour at the comparison target. Existing
openings keep their previous rosters. A scenario builds a complete staged
state through normal orders and publishes it only on successful admission.

### Capability and authority

`BattalionType` extends the stable catalogue with IDs 10 through 14.
[Establishments](combat-support-establishments.md) hold immutable
personnel and equipment allowances, movement profiles, supply demand and
support ratings. The physical UnitId owns one inventory, fractional loss,
phase, deadline and duty count in the artillery ledger. Local specialists
carry no indirect-fire ammunition. Replacements refill personnel only.
Deployment lasts at least as long as recovery, so issuing and cancelling
movement at a pause cannot bring a team back early.

An eventual Formation Designer can read `BattalionType::ALL`,
`definition()` and `support()` to price a proposed roster. It will need a
validated OOB transaction to instantiate a physical unit and its one
material record. Existing formations keep their physical identities through
a [change of command](combat-support-command.md). Derived summaries and
counter groupings have no authority to create or duplicate equipment.
`support_command` follows effective links, including timed loans. Each
admission still checks the present command, eligible recipients, staffing,
supply, orders, direct engagements and reserved duties.

### Fixed-tick work

A derived roster flag keeps earlier games on their existing combat path.
An exchange uses active participants and at most seven indexed stacks to
select one anti-tank source per side and one defending engineer. The cap
uses the actual adjusted armoured contribution. Immediate recovery prevents
reuse by another battle or crossing. Ordered deadlines and coordinate
notifications wake affected observers. National reviews score available
specialists through the existing country policy. The local estimate includes
eligible field preparation and gives no forecast of exact anti-tank losses.

[Engineering](engineering-and-air-defence-v2.md) reduces the river portion
of an eligible individual edge. Only the executor commits the duty.
Formation route fields and strategic admission price the ordinary edge.
The countdown survives later changes to the team. `air_defence_status`
exposes equipment and readiness with no air mission or targeting state.

### Persistence and presentation

V19 wraps the V18 material payload with a support rules version and the
latest local report per battle. Loading checks the envelope against the
physical roster, equipment arithmetic, current phase, deadlines, provider
type, side, power bounds and single use per exchange. Rebuilt indexes own
no decisions. The legacy byte layout remains unchanged when there are no
specialists. The [verification report](combat-support-v2-verification.md)
covers a previous-client V18 file and a fresh-process V19 continuation.

`ech_app` projects the current records into existing counter, command,
stack and inspector views. The guide observes short phases at tick
resolution. Its matching save name, canonical digest and observed steps
stay local to the client. The screen and the capture driver cannot author
a successful observation or skip a simulation admission.

## Artillery and Fire Support V1

The [artillery exercises](artillery-fire-support-v1.md) use the existing
Northern Italy Free Play scenario and an opt-in order of battle. The
original sandbox and six-role openings retain their rosters. See the
[verification report](artillery-fire-support-v1-verification.md) for
the measured costs and replay checks.

`ech_core::MicroHexMap` indexes physical centres and the actual members of
each loaded parent. A target cell indexes covering Battalions in
`ech_sim::state::artillery`. Movement removes coverage and arrival publishes
it again. Deadlines use ordered tick and unit keys. Neither the map cache
nor the reverse index owns a decision. Dynamic eligibility follows the
current [command chain](artillery-command-v1.md) at the point of use.

Only an active combat pulse can consume ammunition for indirect support.
Its allocator selects up to two sources per side, adds bounded power to
the existing loss calculation and records the supporting combat by
physical ID. A separate reverse index permits local release on withdrawal,
direct engagement and battle termination. A reporting change rechecks
actual commitments. Gun losses follow direct strength loss with a retained
fraction. Personnel transfers and replacements have no equipment credit.

Save V18 adds the inventory ledger, deadlines, fire policy, commitment,
combat reports, rules identity and geographic fingerprint to the previous
payload. It validates supply cadence, exact ammunition balance, physical
identity and support relationships before publishing the restored session.
The coverage, deadline and combat indexes are rebuilt. Earlier envelopes
remain available for rosters without artillery. No guide, range mesh or
work counter enters the authoritative snapshot.

`ech_app` binds the inspector controls to one owned Battalion. A command
receipt follows the same country boundary as movement. The amber perimeter
uses the physical query only when the selected source, position or range
changes. The save exercise compares canonical digests at successful save
and validated load. Only a matching file continues that local lesson.

## Specialised Battalion Roles V1

The [six capability records](battalion-capabilities-v1.md) live in
`ech_sim::battalion`. The physical unit carries its stable profile through
calculation, loan, casualty, replacement and return. Headquarters stay
separate. The mixed Free Play constructor is opt-in. New review openings
use the installed map and ordinary country commands.

`GameState::battalion_composition` reads derived counts of on-map
Battalions through effective parents. Validated membership rebuilds the
index, and removal subtracts a leaf through its current ancestors. The
client uses these counts in the command dossier. Local zoom fractions
continue to reflect physical locations. A [mixed waypoint](battalion-mobility-v1.md)
retains its admitted terrain costs. A later attachment changes the roster
without changing the accepted journey. Local screens contribute additional
indexed cells to force reports only within the existing observation rules.

`state/command_lifecycle.rs` checks sources after a permanent handoff
commits. An eligible empty runtime Corps, Army or Army Group can release
its dedicated HQ. Each release checks its immediate parent in turn.
`SetCommandRetention` and `DisbandEmptyCommand` go through country
validation. Inactive identities preserve historical links. Released HQs
leave occupancy, orders, active selection and staffing. National accounts
receive actual staff and unspent stock back once. A named officer can fill
a funded vacancy again without adding people to the pool.

Save V17 carries specialised profiles, mixed pace and command lifecycle
state when needed. Earlier infantry games retain their original envelope.
The composition cache, guide progress and observed race lead are local or
reconstructed. See the [player exercises](specialised-battalion-roles-v1.md)
and [verification report](specialised-battalion-roles-v1-verification.md).

## Strategic Redeployment V1

[Player controls and reviews](strategic-redeployment-v1.md) use
`GameCommand::Redeploy { unit_ids, target, append }` at the country
boundary. The client expands the current effective selection, including
physical HQs, into a stable snapshot. The simulation checks authority,
deduplicates IDs and admits each eligible participant before handing it
manual ownership. Ordinary duties stay attached. A rejected replacement
leaves that unit's queue, plan and combat ownership intact.

In `ech_sim`, `state/relocation/deployment/player/redeployment.rs` builds a
temporary tree of the selected members and their effective parents. The
existing formation layout allocates subordinate footprints, using projected
origins for queued moves, indexed inbound reservations and shared directed
microhex fields. The private layout key for unrelated roots never enters
the OOB. No command, frontline or physical unit is created by the move.

`state/redeployment.rs` adds preparation, travel and reassembly to the
ordinary indexed movement loop. The movement order owns the current route,
edge progress and waypoints. Transport retains rules, countdowns, queued
paths and arrived or interrupted holds by stable ID. It checks the occupied
cell and next step on active ticks. Existing physical movement handles
contact, occupancy, capacity and transfers across cell boundaries. The
client reads progress and estimated time from retained state. Guide receipts,
visual markers and profiling counters have no authority.

Save V16 carries this state when present. Load validates rules, owners,
phases and route consistency before rebuilding indexes. A subsequent loss
of control is checked on execution so a save between capture and the next
step resumes consistently. Without transport state or non-default rules
the previous version selection still applies.

Future rail infrastructure can narrow the friendly-edge predicate and
change pricing in both the shared approach and execution. Any finite
capacity reservations would need deterministic command admission, release,
invalidation and persistence alongside the movement order. V1 models
neither physical infrastructure nor a transport economy.

## Presentation Scalability V2

[Zoom and stack controls](presentation-scalability-v2.md) sit entirely in
`ech_app`. `Overview` maps five automatic tiers onto three rendering paths.
The camera projects a microhex in UI pixels. The density term uses the
target region's cached occupation, independent of rendered counts. Each
boundary has separate enter and exit thresholds. The wheel passes through
map counters while panels, modals and captured gestures keep input priority.

`MacroUnitCache` indexes current physical membership by stable ID and actual
loaded region. It keeps distinct, mutually exclusive partitions at each
command level. Local components use occupied cells and bounded proximity.
An Army label derives from a real command chain and a regional Battalion
count covers the whole side in that region. HQs remain separate. Movement,
removals, visibility, map changes and effective command changes including
expiry invalidate the relevant caches. Camera projection reads the published
anchors. A selected parent still addresses its full effective roster.

`MicroStackCache` supplies one face per faction and occupied hex. A viewport
query feeds both rendering and hit rectangles. Small views use shared
artwork. Dense tactical views use the UI renderer's textured quads and
atlas. Formation widgets recycle vacated slots across adjacent tiers for a
bounded interval. Retired slots immediately lose their pick identity and
label obstacle. The stack browser binds up to six rows to live stable IDs
and rechecks membership at release. Raw window edges preserve quick drag
origins and distinguish completed double clicks. No presentation decision
can grant authority, advance time, change OOB membership or write a save.

`context_help` dispatches by typed button action, with dedicated providers
for live values. Keyboard focus takes precedence over pointer hints. The
overlay passes through input. `ECH_HELP_AUDIT=1` checks visible button
registrations in opt-in runs. See [verification and measurements](presentation-scalability-v2-verification.md)
for cache boundaries, the workload and the remaining costs.

## Player Command Authority V1

The [current controls](player-command-authority-v1.md) distinguish direct
orders from the reviewed planning workflows below. A contextual click
captures stable physical IDs from effective membership. The country command
boundary checks each recipient. `PlayerOrder` classifies the destination
from live control and allocates capacity through the bounded group allocator.
The allocator favours the point and the near flank, using axial dot and cross
products from queue origins. An HQ needs friendly ground. Travel, engagement,
attack eligibility, capture and defeat stay in the existing execution systems.

Successful recipients own a manual hold independent of route lifetime.
Automatic planners consult that ownership even after completion or failed
contact. `ResumePlan` releases selected holds, clears outstanding manual
waypoints and wakes relevant work without cancelling a live battle.
Only non-empty manual ownership requires save envelope V15. Older envelopes
load with empty ownership. The guide observes ordinary controls, selection,
receipts, hierarchy and physical occupancy in the presentation layer.

## Tactical Formation AI V1.2

The [historical player guide](tactical-formation-ai-v12.md) describes this
reviewed path. Activate **Relocate → Plan formation march** before the
whole-command hostile click to use formation advance
preview. For a delegated local task the selected command, author of the
line and executing formation can be three different identities. Follow the
actual child line back to its source. Require a resolved, single open
primary and the selected branch's committed sector. A nearer sector in the
Corps or Army excludes the target. A parent review is a fresh proposal for
the displayed command. It needs its own approval.

The existing country command revalidates the preview before committing it.
The Army owns the point objective, its Corps owns execution and the admitted
snapshot is restricted to eligible selected members. Standalone commands
can own both. Neither selection nor a sector grants a second plan on a busy
source. A scope retains the execution line, selected branch, sector and
positions. Compare topology, responsibility, line, participation, membership
and roster revisions before recomputing the partition. Lost authority
prevents further execution. Physical protection of the executing parent's
front still takes priority over an offensive step.

V1.2 resolves Auto at admission. A short directed terrain search retains
cost by cell and steps remaining within the four-hex objective radius.
Related approaches share local friendly cells. Each participant keeps its
own permitted hostile lane and terminal. Reserve allocation, ordinary
attacks and breach widening respect the retained lanes. The existing
offensive planner, coverage checks, local estimator, failed-contact latches,
movement reservations, recovery and topology publication remain responsible
for execution. A colour change cannot satisfy a terminal without a physical
eligible holder. An emptied shoulder stays required and reports
`NoEligibleSnapshotHolder`. See [save compatibility](save-load-v1.md).

Ctrl-right uses the original handoff or temporary group command. The
client resolves an exact destination, preserves UI button capture through
release, and clears no simulation ownership during preview. Effective
command can change while administrative ancestry stays intact.

## Tactical Formation AI V1.1

The [Free Play guide](tactical-formation-ai-v11.md) covers the controls.
Hierarchy creation previews and commits use the same checked transaction.
An active command may change its reporting parent while retaining its own
mission. The validator checks effective branches, participant snapshots,
pending transfers, country ownership and the receiving hierarchy. A superior
cannot take a child away from another command's execution by changing the OOB.
An explicit handoff or release resolves that conflict. A new report remains
outside the receiving operation until admitted. This applies to direct
assignment, the compact tray and the country command boundary.

`FormArmyGroup` is appended to the command protocol. It accepts active
independently commandable Armies with physical HQs, effective manoeuvre
strength and a common administrative Force and country. It uses the regular
new-command HQ placement and personnel accounting. The resulting Group
coordinates reporting. Army sector delegation remains with its Armies.

The client retains the pointer stroke, indexed boundary candidates, undo
history and invalid-preview hints. Ctrl is latched at press. Connected picks
walk the exact incident graph in both directions, stop at ambiguity and
require a shorter sector beyond 256 edges. Freehand uses the projected
edge scale and up to 24 interpolated samples per gap. Only the final checked
edge chain crosses the simulation boundary. Idle Ctrl-right-click assignment,
map authoring, and changing a frontline's participants are separate routes.

New eligible human Free Play lines stamp deployment policy 3 in the existing
version field. Version 2 sources keep their deployment behavior. Sector
staging uses committed local responsibility and retains suitable destinations.
The usual sampled search can expand to remaining owned edges when the
samples have no legal anchor. Failed anchors register local watches. The
inspector consumes retained duty and destination data. Existing support,
manual orders, separate pockets, and active objectives retain their authority.

For a new implicit lower-formation point approach beyond first contact,
the local estimator checks shortest approaches for intervening defenders.
Open approaches initially allocate one edge per three members, rounded up.
Occupied approaches retain the wider supporting line. Both still use the
ordinary offensive planner and its donor, combat and capture checks.
Objective policy 3 checks for physical engagement or an active order owned
by the plan before treating an advancing participant as progress. Older
policies 1 and 2 keep their prior evaluation. The existing version fields
carry these choices through save, restore and replay.

## Tactical Formation AI V1

The [player walkthrough](tactical-formation-ai-v1.md) follows the ordinary
Free Play command path. A friendly destination uses the reviewed march.
A hostile point requires an eligible source and a valid local objective.
An Army delegates it to one Corps. An independently capable Regiment,
Brigade or Division with an unpartitioned source uses the tactical policy.
Queued direct orders, explicit participant scopes, Army delegation and
organic Regiments keep their existing controllers.

The simulation snapshots effective branch responsibility and adds up to
six adjacent, traversable friendly approach cells per participant at the
primary source anchor, within four cells of the target. These are ordinary
saved lanes. The tactical policy applies only where the operation has no
explicit participating formations or component sectors. This keeps all
previously delegated sector responsibilities intact. Local breach support
remains bound to the captured branch and the existing depth and connection
tests. The retained objective policy is 2 for these new captures. Version 1
continues through the previous ordering logic. The binary layout is unchanged.

Each dirty offensive review uses its admitted inputs and a temporary local
position index for adjacent supporters. Occupancy, readiness, supply-adjusted
power, terrain, exposure, formation reserves and committed frontage still
gate action. A branch gets its first eligible mover before follow-on movement
uses the remaining commitment budget. Inbound stack points are counted within
the plan. The movement engine validates final capacity across all commands.
HQ movement stays under existing positioning policy. Tactical capability
returns neutral experience, staff, initiative, caution and communications
adjustments. It cannot grant a country actor or commander permissions.

The HUD badge and tray enumerate current independent roots separately from
the national attention roster. They share the OOB and map selection. The
Operations tab reads the retained point, participants and physical orders.
Opening it cannot dispatch a review. The [acceptance report](tactical-formation-ai-v1-acceptance.md)
records coverage, measurements and limits.

## Command transitions in Free Play

The [V1.1 controls](command-ux-v11.md) use current operational ancestry for
selection, recall and March batches. A detached organic Corps and its former
Army can receive separate destinations. Structural admission still checks
administrative ancestry. An explicit higher-command march reviews eligible
lower marches and rechecks the old orders before committing a replacement.
Route allocation and reservations use the existing movement engine.

Reviewed reporting changes can keep the moving command's own eligible march.
Leaving a shared superior's command releases the departing branch's claims.
Explicit frontage creation and participation use validated replacement state
so a failed command preserves earlier movement. A shared superior march,
combat or a protected duty can still prevent a join. Review freshness covers
new march identity as well as membership for join requests. The save layout
is unchanged. The ordinary command and ownership records remain authoritative.

The review browser filters a static catalogue in `ech_app`. Its search,
category expansion and navigation belong to the client. Prepared reviews
reuse the Free Play session and validated simulation commands. They confer
no authority on a normal launch. The [verification report](command-ux-v11-acceptance.md)
links to the release measurements and native workflows.

## Command presentation and measured work

The [player guide](command-ux-performance-v1.md) covers the shelf, map gestures,
frontage artwork and F1 reference. Shelf paging, compact layout, dotted links,
control hints and navigation belong to `ech_app`. Inspector links recheck
the displayed owner and current duty before using the same command review as
keyboard shortcuts. Decorative marks sample converted, joined components.
Only the complete committed chain supplies line hits. Shifted labels, coverage
observations and the historical display cannot confer assignment authority.

Route summaries follow the current effective hierarchy. Each selected group can
show a real journey and one obstruction. The formations view hides dotted links
to hidden Battalion counters. Dirty stack rows rebuild per coordinate and
faction. Large local presence groups maintain exact radius-two counts with
stable tie-breaking. The renderer owns all these disposable projections.

In `ech_sim` the active march ID set is a disposable index over leases,
including arrival holds. Ownership changes invalidate it. Save, equality and
replay still use the actual leases and plans. Local contact traversal shares
prefixes over the validated degree-two graph and keeps candidate ranking.
Occupancy entry checks finish before either sorted stack is changed.
See the [simulation](command-ux-performance-v1-simulation.md) and
[rendering](command-ux-performance-v1-rendering.md) reports for comparisons.

## Relative combat strength and force preservation

[Operational AI V3.1](operational-ai-v31.md) selects national policy 4 for
a fresh Free Play opponent. The host supplies an explicit posture. Manual
play still starts without a national controller. Earlier review scenarios
and saved policies retain their original versions. A local
`SetForcePosture` command binds to one eligible Army or Corps and uses the
same country authorization as commander settings. It never changes those
permissions. A change invalidates outstanding approval without lifting a
pause, retry limit or commitment.

`state/strength` derives current evidence from effective membership and
admitted scopes. The Army uses the union of contact cells. One cell belongs
to its closest opposing edge, with scope order resolving ties. Occupancy and
combat indexes let each observed active defender contribute once. The
observation adapter and local attack estimator in `offensive_planner` serve
both execution and intelligence. The planner accounts for its own calls
separately. The report retains bounds and provenance, with no enemy IDs.
See the [limits and extension points](operational-ai-v31.md#observation-boundary).

A due policy review or an approval observes current authority. Rendering
reads a distinct, disposable publication updated after command summaries.
The cache uses effective membership revisions, a reverse index of watched
coordinates, source and formation notifications and staggered deadlines.
It may lag or be rebuilt without changing a decision. A fixed budget limits
the number of reports serviced per tick. The national controller checks
the objective corridor, individual responsible Corps and supply access
before issuing ordinary commands. Critical relief uses the same submission
slot. The human command path never applies the autonomous admission gate.

## Optional Free Play opponent

[Autonomous Opponent V1](autonomous-opponent-operational-ai-v1.md) adds one
host-owned country grant at fresh Free Play setup. The simulation runs its
due review after handoffs, summary refresh and commander intelligence.
National orders cross the country admission boundary. The Army delegates
execution to the existing Corps plans. No formation inherits a permission
from the country controller. The app renders retained decisions and can
request an explicit paused takeover that retires the grant.

For games without V3 mission or recovery history, V11 carries the grant and
policy record only for an active opponent. Manual Free Play and games after
takeover then keep V10. Earlier formats load with no national
controller. The progress inspector combines current child execution with a
disposable observation window. National reviews maintain their own saved
progress markers and never consult the display window.

[Operational AI V2](operational-ai-v2-dynamic-frontlines.md) keeps the same
envelopes. Its controllers use policy 2. Policy 1 remains readable. Corps
roles derive from the current admitted child plans. A follow-up needs fresh
national approval through ordinary objective revision and execution. Local
defence stores measured concentrations alongside contact and penetration
observations. Only a proven primary generation supplies Army attack sectors.
Children exclude secondary contacts of their parent, including when their
own scope geometry stays unchanged. Pending geometry grants no authority.
[Replay, scheduling and performance evidence](operational-ai-v2-verification.md)

[V2.1](operational-ai-v2.1-stabilisation.md) counts only current, admitted
manoeuvre participants without manual overrides toward available ready
power. The original admission threshold and failed contacts survive roster
changes. Command cards read the existing display samples, which expire
and have no authority. Operations pages are client-local and revalidate
the selected command, projection generation and delegation revision.
Developer openings use the Free Play host grant and ordinary game commands.

### Independent frontage and local recovery

[Operational AI V3](operational-ai-v3.md) uses policy 3 for its adaptive
review games. The original AI reviews still opt into policy 2. The host grant,
country command checks and one-submission review limit apply to both.
National review considers a bounded set of independent commands for containment
and can propose an amendment to the existing Corps execution. Manual sandbox
games receive no country controller.

`ech_sim::GameState` owns independent missions. Their stable IDs bind a
source, a non-primary component and generation, exact ordered edges, a command
and an admitted roster. A closed hostile interior permits containment or
explicit reduction. A validated detached open span permits holding only.
Corps keep the proven primary and inherit secondary exclusions. An otherwise
blocking open split needs independent cover for each unsupported span.
Pending projections suspend work. A split can retain only a proven survivor.
A secondary merger requires reassignment. Reconnection to the primary or
verified clearance finishes the old duty. Release stops its own orders and
combat participation. None of these transitions reparents formations.

Recovery evidence is a read-only view of live execution and retained decisions.
The selected stamp identifies one participant, origin, plan revision, contact
or obstacle and topology generation. Admission rechecks duties, current
coverage, supply and readiness before considering a route or attack. Friendly
transit beside a lane cannot add objectives, secondary contacts or breach depth.
Only an explicitly admitted contact retry can remove that contact's failure
through recovery. Assisted proposals require approval. Delegated recovery
requires both operation management and resume permission.

V12 wraps the existing payload with optional national control, mission history,
deadlines, failed contacts, recovery attempts and active transit restrictions.
Canonical continuation includes those records whenever present. The Bevy
inspector keeps paging, highlight and confirmation state local. Its reads
cannot advance a review, search routes or grant authority.

## Free Play sustainability

[National production](free-play-sustainability-v1.md) runs in ech_sim before
local distribution. Country-authorised allocation changes and fixed-point
progress share the operational save envelope from v10 onward. The client
reads ProductionReport for the controlled country and submits SetSupplyFactories.
Commander policies do not allocate factories.

The scenario catalogue presents Northern Italy Free Play and the Piacenza
logistics encounter on the same V3 terrain. Free Play composes the existing
deployment, river, country, personnel, commander and supply rules through
`ech_sim`. Its new versioned identity keeps legacy save bindings and starting
rosters separate. The manual sandbox supports local country switching.
With a national opponent, the host validates the actor against its grant.
[Free Play setup](northern-italy-free-play.md)

[Operational Command Intelligence V1](operational-command-intelligence-v1.md)
adds a formation-level decision stage after fixed-tick handoffs and summary
reduction in `ech_sim`. It reads own-side observations, ranks bounded proposals
and submits authorised actions through ordinary command admission. Army intent
still executes through Corps. A player or future host changes policy and reviews
proposals using stable IDs. The inspector reads retained decisions and never
drives the scheduler. The optional v9 envelope retains decision inputs, action
ownership, pending work and linked support reports. Earlier saves start Manual.

Country ownership uses stable `CountryId` values in `ech_sim`. A session resolves
physical unit and source ownership when it installs a validated scenario. Typed
personnel accounts, supply balances and aggregate factory counts share this key.
Tactical control remains side-based and operational assignments retain their
existing formation IDs. A version-seven save binds explicit national authority
and allocation continuation. See [Countries and National Resources V1](countries-national-resources-v1.md).

[Personnel, Commanders and Command-Assignment Usability v1](personnel-command-usability-v1.md)
adds opt-in typed personnel and named-officer sidecars to pure-Rust simulation
authority. Existing combat losses feed one conserved personnel transaction;
fixed-tick replacements consume typed finite pools through current supply
connection data. Cached summaries and stable officer/formation IDs feed the
retained HUD. A v6 save binding retains staffing, fairness residuals, identities
and intentional independence without changing v1-v5 layouts. Operational HQ
assignment preserves administrative ancestry, physical units and manual orders.

[Temporary Battle Groups and Attach/Detach v1](temporary-battle-groups-v1.md)
names existing physical command hosts and records individually owned Battalion
loans in the same operational-assignment graph. Pure-Rust preview/commit admission,
owned return and tick expiry share normal membership invalidation and operation
ownership. The optional v5 save envelope retains loan identity and absolute timers;
pristine v1-v4 encodings remain unchanged. The app adds transient authoring and
existing-inspector management, without another executor or physical HQ.

[Supply-aware Opponent and Logistics Encounter v1](logistics-encounter-v1.md)
adds opt-in commander selection over completed own supply observations. Its
separate version-four save binding retains observations, hysteresis/cooldowns
and local resupply intent alongside existing command leases; v1-v3 encodings
remain unchanged. All execution uses shared faction-validated commands and the
existing destination/movement/contact workers. The client-only Supply view
projects cached known-source/access records without supplying command inputs.

[Basic Supply and Isolation v1](basic-supply-v1.md) adds an opt-in V3 scenario
policy in pure Rust. Stable physical UnitIds own integer stock; scenario sources
share bounded friendly, uncontested weighted fields and finite per-cycle output.
Supply never derives isolation from frontline topology, HQs, cities or camera
state. Derived attack/recovery values use the shared simulation arithmetic;
old supply-off scenarios and v1/v2 saves retain their original identities.

[Save/Load v1](save-load-v1.md) adds a pure-Rust full-authority snapshot, bounded
versioned codec and isolated restore validation in `ech_sim`. `ech_app` owns
named save/load dialogs, the command-boundary capture, single background job,
immutable-content resolution and adjacent temporary-file publication. Restore
retains simulation decision history, rebuilds derived indexes and resets client
input/presentation caches without reissuing scenario opening commands.

[Objective-driven Frontline Orders v1](objective-driven-frontline-orders-v1.md)
adds optional point intent to an existing frontline source. Transactional commands,
fixed targets, effective participant snapshots and retained holder duties live in
`ech_sim`; existing defensive routing and offensive execution perform the work.
The app owns only the draft, cached target label, marker and contextual controls.
Operation progress remains separate from scenario victory.

[Playable Opponent Encounter v1](playable-opponent-encounter-v1.md) adds a separate
Northern Italy V2 scenario. Its recurring commander, objective interval and
terminal outcome live in `ech_sim`; the app presents them and uses the existing
fresh-session reset. The Italy sandbox and finite V3 regression scripts retain
their own configuration.

Current force representation and map gestures are described in [Three-level force presentation](force-presentation-v1.md). It supersedes the two-level overview and retired-HQ-double-click descriptions below. Tactical, local Formations and geographical Macro views share retained caches and preserve stable logical selection.

[Formation Movement V1.2](formation-movement-v1-2.md) adds
`PlayerFormationMarch` for Regiment through Army and supported Army Group
commands. `MarchFormations` admits separate roots on one unpublished state,
so each later assembly sees earlier inbound reservations. The V1.1
`MarchFormation` entry point retains its original scope. Each carries a membership
snapshot, eligible routes and exclusions. Admission regenerates the proposal
and checks consequential fields before installing any work. The parent
retains stable IDs and owns only admitted members. Existing movement resolves
every step. Excluded members keep their duties, and a later accepted direct
order takes only its own unit. A disposable membership revision stamp skips
unchanged roster checks. Pending transfer and operational leases remain
authoritative.

The player planner recursively allocates connected subordinate areas from
effective membership. A leaf can borrow an available slot from the nearest
containing area. No two admitted members of one march share a destination.
Command nodes without a physical HQ use a virtual anchor. An active HQ
can move while its staff is filling. Zero-strength Battalions stay excluded.
The formation planner shares a directed approach to the assembly area by
movement profile, side and stack cost. Local searches reuse gateway trees
within the same proposal. No field survives a change in the input state.
`ech_app` consumes the retained preview, renders the routes and owns all
selection and paging. Army and Corps balance bars use the current force
report and omit comparisons when contact or authority is insufficient.
[Reposition Formation](formation-relocation-v1.md) remains available for
legacy complete-plan commands. Both inputs use the same relocation records.
An eligible organic Regiment can assemble around a coordinate without an HQ.
Replacement supersedes only successful participants of the same formation.
`AppendFormationMarch` rechecks the previous roster and retained waypoints,
plans from their endpoints and keeps current edge progress. The movement
index maps final destinations to ordered active IDs and back. It is rebuilt on
restore and checked against active orders. Intermediate steps use live capacity.

[Command-input compatibility and compact counter access](command-input-compatibility-v1.md)
describes the shared-hex layout and earlier modifier rules. Physical HQ
selection stays separate from formation selection. A completed right-click
checks formation identity, target, selection revision, modifiers, drag and input
ownership at both edges. Hover keeps only an anchor marker. Ctrl-right-click
resolves the current portrait, unambiguous HQ or exposed friendly rail.
U requests independence. Reporting-only requests call `preview_rapid_assignment` in
`ech_sim`. Single idle requests can go straight to country admission.
Other requests open the normal handoff review. Army allocations pin a
destination per canonical root and revalidate the whole reporting change on
one candidate OOB. V requests reviewed withdrawal or deletion of an owned
line. `ReportAndJoin` combines reporting and explicit participation in the
clicked sector in a single renewable handoff.

`OrderFormationAdvance` renews a point objective or a bounded tactical
group order. An Army delegates to one real Corps sector. Transferring an
existing legal approach to offensive safety preserves progress until the
ordinary coverage planner can release donors. Point objectives, combat,
manual overrides, failed-contact latches and reserve commitments continue
through their original executors and save records. No display cache is a
source of command authority.

[Command interface and Order of Battle V3](command-interface-oob-v3.md)
keeps the formation catalogue, physical-unit lookup and visible row pool in
the application. The four views share stable identities and effective relationships.
The presentation refreshes visible summaries after a change. A dynamic filter
can require reevaluating every candidate. Readiness retains depleted units
while the manoeuvre count follows the simulation's eligibility rules.

The horizontal shelf and vertically paged rosters share the HUD layout,
military markings, command accents and selection context. Physical counters
keep their UnitId. A proposal maps a single selected Battalion to its existing
command record. Drag state captures the actor, source IDs, revisions and window
geometry. Dropping, right-clicking and keyboard activation all use the
organisation manager's transfer review. A selected Battalion's report can
open the same handoff review. Only confirmed commands enter the existing
queue. UI state and ten selection groups remain local to the session.

[Command Organisation and Operational Command UX V1](northern-italy-free-play.md#command-organisation)
uses the controlled country's indexed independent roots, the effective OOB and
stable client selection for the roster, expanded hierarchy and commander shelf.
The shelf caches effective paths and membership by country, visibility and OOB
revisions. Its paging and the dock's review, filters and drag state are local.
The same HudLayout rectangles govern drawing and pointer capture.

The hierarchy adapter resolves explicit formations and physical HQs. Lightweight
source checks share admission with ech_sim. On explicit review, the simulation
runs the real structural transaction on an unpublished copy. Confirmation
checks the proposed hierarchy, shortages and membership again before queueing.
A transfer carries the original membership revision and stable formation IDs.
Admission validates all sources, destination capacity, operation and loan
ownership and the resulting OOB before publishing a replacement. A same-tick
override has no historical interval. Older overrides end on the previous
inclusive tick. Returning to an organic parent removes the override.
An explicit independence period suppresses inheritance while leaving the
administrative record and all physical identities intact.

[Command Interaction and Reinforcement V3](command-reinforcement-v3.md) routes
shelf gestures and the organisation window through the same national transfer
preview. The selection is a canonical set of effective roots. Physical counters
and local presence lists retain their separate selection semantics. An Army
card resolves lower commands to eligible direct Corps. The chooser orders
valid options by effective battalion count, then stable formation ID.

An uncommitted independent Division, Brigade or Regiment can join a Corps.
An independent Corps with compatible duties can join an Army. These two arrivals preserve
the destination's explicit Corps participation lists and Army delegation.
The transfer leaves accepted plan rosters, controllers and pending work in
place. Defensive input comparisons consider retained participants only.
**Join frontline** revalidates the direct relationship and duties and queues
the existing participation command. A newly attached Corps receives no
delegated sector until explicitly admitted.

[Live Command Reorganisation and Operational Handoff V1](live-command-handoff-v1.md)
extends that boundary with a country-owned review and an atomic amendment.
Immediate confirmation repeats the review. A deferred request retains the
selected units, reporting lines, affected operational sources and intent.
It rechecks these on fixed ticks, independently of rendering and input.
Only a successful unpublished candidate replaces authority. The Corps keeps
the actual defensive and offensive controllers. An Army sector change uses
the existing contiguous partition and leaves the Army's authored line alone.
Version eight saves the handoff history and independence periods. See the
[save format notes](save-load-v1.md#command-handoff-extension).

The OOB combines its existing organic child index with a private reverse
index of possible non-organic assignments. Every candidate must still pass
the effective-parent check at the requested tick. Repeated intervals for one
child share an entry. Display order and stable unit order are unchanged.
This bounds the work of updating visible assignment rows to their branches
and possible attachments. Load reconstructs the index from the OOB definition.

Independent command counts use the same admission checks as individual
destinations. Command and tick boundaries publish dirty country rosters after
responsibility changes. These indexes are disposable. Existing saves carry
the reporting relationships, line participants, delegation and execution
snapshots needed for continuation.

Create Corps and Form Army have visible text buttons. Local browsing with retained
selection shows a grouping-only toolbar, so inspection keeps explicit hierarchy
actions available without turning local members into recipients. The adapter
uses the authoritative creation preview. A new Army can keep an independent
Corps with its defensive, offensive, march, reserve and combat duties intact.
A pending handoff protects both ends, including the implicit organic return
destination. Existing superior authority, timed reporting and an independent
containment mission require resolution before creation. Regrouping loose
formations still checks conflicts. Selection toolbar dimensions and command-card
clearance are shared by drawing and picking. Generated logs/captures stay under
ignored `target/`; only a small review set is kept in `artifacts/`.

V1.3 adds mandatory Army-to-Corps delegation, one-time Corps allocation, coherent reserve snapshots and retained offensive reorganisation. `OperationalCommandState` stores graph relationships, incremental direct-child summaries, delegation identities, reserve commitments and due queues in pure Rust. Army sources never acquire a Battalion roster or controller. See [Operational Command & Reserve Cohesion V1.3](operational-command-reserve-v1.3.md), which supersedes the earlier Army exclusions and flat execution described below.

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

`Unit` owns stable identity, faction, role, last authoritative coordinate, movement profile, compact `CombatProfileId`, integer Strength/Organisation maxima and current values, and explicit Active/Routed/Defeated disposition. A no-retreat `Defeated` unit remains in the authoritative unit map and the OOB's stable unit/formation indexes with its final coordinate intact, but leaves occupancy, contact influence, and on-map presentation. This is a terminal battlefield-disposition result for the current prototype, not unit deletion and not a surrender or encirclement model. Shared immutable profiles keep provisional Infantry values separate from per-unit state; HQ profiles cannot initiate combat and contribute no ordinary combat power. Equipment, experience, ammunition and fuel remain absent. Opt-in supply stock lives separately in GameState by UnitId under Basic Supply v1; old scenarios remain supply-off.

`GameState` owns the authoritative map, units, territorial control, commands, movement-plan history, combat state, recovery policy, frontline orders/deployments and Corps-line participation, HQ-position preferences and pending positioning work, stable runtime-formation/unit allocators, and deterministic `SimClock`. Units are stored by `UnitId` in a `BTreeMap`, producing unambiguous lookup and stable ascending iteration. A second ordered coordinate index maps each occupied hex to a sorted `Vec<UnitId>`. `StackCost`, `StackLoad`, and `StackCapacity` keep unit footprint separate from unit count; the provisional capacity is four points and current Battalions/HQs cost one. Friendly remaining capacity is enterable, hostile occupancy and excess load are rejected, and execution rechecks capacity before atomically moving between indexes. Rebuildable ordered indexes identify active movement, due combat/recovery, hostile contact, deployment retry, and pending HQ-position work without replacing retained authoritative records.

The deterministic provisional scenario builder is separate from `GameState` storage and validation. In the standard starting roster, each faction has five independent roots: three Infantry Divisions (each three organic three-Battalion Regiments), a four-Battalion independent Brigade (two two-Battalion Regiments), and a three-Battalion independent Regiment. Each side has thirty-four combat Battalions and five physical HQs: three Divisions, Brigade and Regiment. All seventy-eight units have unique valid placements on the radius-10 synthetic map. No Force, Army or Corps record or HQ exists at standard startup. The separate Personnel and Command Sandbox v1 adds an Army and Corps HQ per side, for eighty-two physical units on the unchanged Northern Italy V2 map. Strength counts describe available manoeuvre strength, not permanent all-forward rules. The historical two-Division hierarchy exists only in explicit test fixtures.

### Defensive operational response layer

`state/defensive.rs` adds source-owned retained threat/response planning above
frontline deployment and Offensive Execution. `defensive.rs` defines serializable
intent, snapshots, component-affine physical reserves, response lifecycle,
manual leases and exact retry memory. Coordinate subscriptions and ordered due
timers wake affected sources. Resolved frontline unit ownership is the single
defensive authority; active offensive and manual orders take precedence.
`MovementPlanSource::DefensiveResponse` uses ordinary friendly-only movement;
an optional scoped participant snapshot on `OffensivePlan` admits bounded local
counterattacks through the existing attack engine. Geometry, capture and HQ
positioning retain their existing owners. See [Defensive Operational AI V1](defensive-operational-v1.md)
for controls, tuning, validation and deliberately deferred behaviours.

### Flat authoritative Order of Battle

The OOB is logically hierarchical but physically flat. `OrderOfBattleDefinition` is the serializable boundary and contains stable `FormationRecord` values, a strongly typed `OobStructuralPolicy`, and `OperationalAssignment` records. Construction sorts records by `FormationId`, validates the whole definition, and builds private dense caches: a stable-ID-to-index `BTreeMap`, a parent-index vector, compressed child offsets and indices, deterministic root indices, a `UnitId`-to-battalion-leaf index, and compact per-assignee operational-assignment spans. Ordinary traversal follows dense integer indices through contiguous vectors after the initial stable-ID resolution. Dense indices are never returned as persistent identity, serialized, placed in commands, or sent across a future network boundary.

This layout avoids boxed recursive nodes, raw pointers, per-node heap ownership, and address-dependent behavior. The same definition always produces the same dense layout, roots, child order, and descendant `UnitId` results. Children are ordered by the HOI-style `display_slot` and then `FormationId`; the slot is presentation metadata and never a second source of parent-child truth. Each record has only one optional administrative parent, which remains the canonical hierarchy relationship.

`FormationId` is a stable ordered serializable `u32` newtype distinct from `UnitId`. Supported provisional kinds are Force, Army Group, Army, Army Corps, Division, Brigade, Regiment, BattalionFormation, and AdHocGroup. `Force` is the scenario root. A `BattalionFormation` is a leaf that references one authoritative on-map `UnitId`; it contains no duplicate position, movement, combat, or occupancy state.

Validation rejects duplicate formation IDs, missing parents, self-parenting, direct and indirect cycles, cross-faction parenting, duplicate sibling display slots within a faction/parent, missing or duplicate battalion unit references, unknown or cross-faction units, and invalid or cross-faction HQ references. Cycle validation is linear in formation count. The provisional structural policy requires 2–6 battalion leaves per regiment and 2–6 regiments per brigade, permits at most six direct regiment/brigade manoeuvre formations per division, and can allow or forbid mixed direct regiment/brigade layouts. These are replaceable scenario rules, not universal historical claims, and their errors identify the violated rule.

`FormationCapabilities::independently_commandable` is authoritative and separate from `FormationKind`: Division, Brigade, Regiment, and Battalion formations can be independently tasked without inventing a new echelon. The provisional administrative hierarchy is `Force -> Army -> Army Corps -> Division -> Regiment -> BattalionFormation`. `ArmyGroup` remains a supported kind that can later be inserted between Force and Army without changing physical storage.

Administrative and operational command are separate. Administrative parentage is stable scenario organization. `OperationalAssignment` identifies an assignee and valid operational parent plus inclusive effective tick, optional inclusive expiry tick, and deterministic sequence. Both independent tasking and non-independent attachments use this relationship without rewriting administrative parentage. Overlapping intervals, cross-faction edges, invalid command parents, and effective operational cycles are rejected. The one implemented runtime OOB mutation is a narrow `CreateCorps` command: it validates and canonicalises two or more eligible stable formation IDs under one administrative Army, allocates a stable Corps `FormationId` and a dedicated stable Corps-HQ `UnitId`, then installs the new formation, HQ, and selected direct operational children in one transaction. Initial HQ placement considers every friendly-controlled traversable capacity-safe rear cell, ranks by the Corps desired-band penalty, summed distance to the selected subordinate HQs, then stable coordinate, and rejects the entire command with `NoHeadquartersPlacement` when no legal candidate exists. A candidate already reporting directly to a runtime-created Corps is rejected before any identity, HQ, or assignment mutation. Selected formations keep their administrative parents, units, and identities; arbitrary reassignment and general OOB editing remain deferred.

Organisational formations do not automatically imply map presence. Every formation may reference an optional HQ `UnitId`; a limited `command_host` fallback remains available only where policy permits a formation without its own HQ. The explicit requirement is `None`, `OwnHeadquarters`, or `OwnOrCommandHost`: Divisions, independently commandable Brigades, independently commandable Regiments reporting directly to Corps or higher, and runtime Corps have their own HQ; independently tasked Battalions and future ad hoc groups may use a valid same-faction host; organic Regiments and non-independent attached specialist Battalions need none. The prototype's independent Regiment, independent Brigade, Division, and Corps HQs are separate authoritative movable `Unit` records. A runtime Corps always points at its newly allocated Corps HQ and never borrows, duplicates, consumes, or shares a subordinate HQ. The starting Force owns its physical HQ directly; runtime Army and Corps creation allocate their own HQs. Only authoritative units participate in occupancy and movement. Command range, bonuses, staff, radio, leader, combat and destruction penalties remain absent. Supply-enabled HQs consume and refill only their own UnitId stock; command relationships never generate or relay supply.

Standard startup has five independent root formations per faction: three Divisions, one Brigade and one Regiment, each with its own physical HQ. No Force formation or Force HQ exists. Corps and Army are created by explicit commands. The effective operational manoeuvre query returns combat-capable, positive-Strength, non-defeated Battalion leaves in stable `UnitId` order for arbitrary command formations. It deliberately ignores Organisation and Active/Routed state so recovery cannot churn responsibility sectors, and it excludes every HQ. Support elements are not modelled; adding combat-capable support Battalions later requires explicit manoeuvre classification before they enter this weighting query. The query supplies Corps frontage weighting and command-level strength presentation without hard-coding nine, four, or three into deployment logic.

### Physical HQ positioning

`HeadquartersPositioningPolicy` centralises inclusive desired and acceptable distance bands in microhexes: Regiment/Brigade `1–2` and `1–3`, Division `2–4` and `1–6`, and Corps `4–8` and `2–12`. These are positioning defaults with hysteresis, not command-range or combat modifiers. Relevant responsibility follows effective operational state: an independently authored formation uses its complete effective line, a direct participant in a Corps line uses only its derived subordinate sector, and the Corps uses the complete effective Corps line. Administrative ancestry never substitutes for battlefield responsibility.

A candidate must be present, traversable, friendly controlled, stack-legal, and closer to at least one friendly-side edge than to its paired opposing side; no fixed global “rear” direction is assumed. Among cells inside the acceptable band, the authoritative integer score is desired-band distance penalty, sum of distances to all friendly-edge coordinates in the responsibility, then `MicroHexCoord`. Candidates are tried in that stable order with the existing friendly-control-only Dijkstra route query and normal terrain/elevation costs. The first reachable result becomes an ordinary indexed `MovementOrder` tagged with HQ-positioning provenance and executes through the normal fixed-tick movement/occupancy boundary; it is not teleported and cannot capture.

The acceptable band prevents churn. A settled HQ inside it remains still, and an active direct/group or HQ-positioning plan toward a still-acceptable destination is retained. A successful direct replacement, append, or group-area assignment for a physical HQ records only its authoritative assigned destination as that formation's manual preference. That exact cell is tried ahead of the optimiser while it remains friendly, traversable, stack-legal, reachable through friendly control, on the rear side, and within the acceptable band; otherwise the preference is removed and deterministic scoring resumes. Relevant order geometry, control, participation, or operational-responsibility changes enqueue stable `FormationId`s in a focused pending set. Elastic projection first checks the owner or participant HQ against the migrated complete frontage or derived sector; a still-acceptable current position or active destination does not enter solver work. Larger accumulated advances or retreats eventually leave the band and use the existing integer candidate/routing solver. Idle fronts, distant control, an unchanged projection, and unrelated Battalion movement perform no HQ work, while loss of responsibility clears only that formation's HQ-positioning-owned plan.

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

`GameState::advance_one_tick()` advances the clock by exactly one tick and is the stable per-tick integration point. It refreshes the effective operational boundary, reconciles pending frontlines, processes pending offensive participants, then the focused pending HQ-position set, then processes stable ordered indexes of active movement, active destination intent, and due combat. If combat revision changes, destination intents are processed again so a completed contact can terminate or freshly replan from post-combat state at the same authoritative boundary. Recovery eligibility is then refreshed for changed units before only due indexed recovery candidates are processed. Retained terminal movement/intent/combat history, settled HQs, and unrelated stationary units are not scanned as live work. Combat, recovery, movement, destination progression, deployment, and automatic HQ movement freeze while the application clock is paused because no authoritative tick advances.

`GameState` also owns an ordered control entry for every present map coordinate. `TerritorialControl` is either `Neutral` or `Controlled(FactionId)`; absence remains distinct and cannot be assigned. A focused control revision changes only when the value changes and is separate from explicit frontline-order revision. The provisional synthetic split assigns all tiles geographically. Runtime occupation changes pass through one cause-aware unit-entry boundary after destination, origin, occupancy, and stack validation. It atomically updates both occupancy stacks, the unit coordinate, hostile-contact influence, and—when policy permits—control. Active organised combat Battalions claim hostile or neutral territory through ordinary movement, group movement, and combat advance. A destination intent's peaceful prefix uses the same ordinary/group entry causes, so hostile-controlled but empty terrain is legal to enter and capture; hostile occupancy, not the control value alone, ends that peaceful prefix. HQs do not claim territory; retreat and frontline deployment are friendly-controlled-only and never capture; Defeated units cannot enter. Initial scenario placement remains a non-capturing bootstrap operation. Scenario construction may optionally install two stable Division-owned demonstration frontline orders for isolated tests/tools, but normal playable startup omits them so hidden scenario ownership cannot claim a formation or compete for its battalions.

`FrontLineOrderId` is host-allocated and stable. A `FrontLineOrder` stores owning faction, commanding `FormationId`, creation tick, activity, revision, optional technical label, and a `FrontLineSectorIntent`. Sector intent contains the explicit player-authored reference edge chain, exact start/end boundary anchors, and a projection-policy version. An axial centre `(q, r)` maps to the integer corner lattice `(3q, q + 2r)`; sorted exact corner pairs identify physical edges independently of owner or traversal direction. Validation checks map presence, adjacency/direction, owner control, opposing non-owner control, duplicate physical identity, and exact shared-endpoint open-chain topology. Only create/edit commands replace reference intent. Operational membership changes and control capture do not rewrite it. Eligibility uses independent-command capability and a valid HQ/command host, so present and future formation kinds—including a future ad hoc formation—share one authority rule.

`GameState::effective_front_line` exposes the current committed primary frontage when available. Authoritative reconciliation combines exact current control, immutable authored intent, a last-valid effective seed and retained multi-component contact lineage. The seed is authoritative continuation history scoped to the same stable order revision and policy version; it is distinct from player-authored intent and cannot be reconstructed from the current map alone. Creation and explicit edit start from the authored chain. After a successful projection, the resolved chain becomes the preferred seed for the next relevant control change. An unresolved result retains the last valid seed only for a later focused retry while exposing no effective frontage, sector, coverage, HQ responsibility, or deployment from it. A resolved line becomes unresolved when neither seeded projection nor proven component continuation can maintain safe local responsibility; historical display is never a substitute. Once that unresolved result is committed, a later relevant authored-region change may retry the cold authored projection and adopt it only if it resolves safely.

The legacy/cold version-two elastic projection uses exact corner-lattice integer metrics; proven multi-component continuation follows the topology rules below. A single reprojection may migrate by four microhexes: weighted squared endpoint displacement is capped at 192 and doubled-edge-midpoint displacement at 768. This admits one-to-three-cell advances or retreats and reasonable accumulated captures without allowing a discontinuous map-wide jump. The current territorial boundary is filtered around the previous effective chain, endpoints remain paired with their previous start/end responsibility, and the selected path must be one connected non-repeating chain whose symmetric deviation from the seed stays inside the local limit. Candidate ranking prefers local endpoint movement and seed continuity, then authored-reference affinity, length stability, effective length, and lexicographic directed-edge order. On this legacy projection path, the authored chain supplies endpoint identity, positive progression, reference preference, and the six-times-authored maximum length. Proven accumulated contact continuation is not permanently capped by authored length. In addition, each effective endpoint may move at most eight microhexes along the authored front's weighted tangent from its corresponding authored endpoint. That exact along-front leash prevents gradual drift into a neighbouring responsibility sector while leaving perpendicular advance or retreat free to accumulate through coherent local steps. The authored line is not continuously rewritten and does not impose the former narrow permanent corridor. Small pockets lose to the coherent continuation when one exists. Disconnected or non-manifold topology, excessive local movement, authored-sector drift, and unsafe split-front choices fail closed to a typed unresolved result rather than stitching components or selecting a distant contact.

The committed authoritative projection records its result and a stamp of order revision, projection-policy version, focused per-order projection revision, and retained seed generation. Focused invalidation uses the union of the current effective-seed corridor and authored fallback/recovery region, so the dependency region migrates with the line without losing the authored recovery wake-up area. A capture checks every order rather than only the newly owning faction, allowing both opposing lines to reproject independently; distant control, occupancy, Organisation, UI selection, and ordinary non-capturing movement do not invalidate projection. Identical ordered authoritative control changes and stable integer tie-breaks reproduce the same derived progression without Bevy entities, dense indexes, pointers, or screen state.

### Authoritative continuation versus disposable caches

`FrontLineContinuationSeed` retains the last successful chain and geometry generation. `CommittedFrontLineProjection` retains the last committed resolved/unresolved result with its `FrontLineProjectionStamp`. Both ordered stable-order-ID maps, and the focused projection revisions deciding whether a result is current, are ordinary authoritative `GameState` fields. The record types support serde; no snapshot format, save/load, networking or replay infrastructure is added.

Previously these records were excluded from equality through `NonAuthoritative`. That was incorrect: seed-local projection depends on the last successful chain, cold authored recovery depends on previously committed unresolved state, and HQ reconciliation compares previous geometry. Equal current maps and authored references do not imply equal continuation histories. OOB invalidation now advances revisions while preserving history; explicit source edits reset geometry continuation while retaining primary source identity, and deletion removes it. Read-only effective queries return current committed results when available. Only authoritative reconciliation commits new results.

Subordinate-sector partitions and diagnostic counters remain `NonAuthoritative`. Partitions are reconstructible from authoritative geometry, participation, operational membership and integer policy. Bevy meshes, selection, hover, inspector text and preview caches remain disposable client state. Tests compare complete future state through repeated advances, unresolved transitions and recovery with disposable caches cleared, including assignments, movement, destination intents and HQ consequences. Losing committed unresolved history demonstrably changes recovery and must compare unequal.

### Offensive objectives and explicit execution

`ech_sim::offensive` stores one `OffensivePlan` per source `FrontLineOrderId`, with monotonic stable `OffensivePlanId`, owner `FormationId` and faction, fixed objective cells and edit revision. `GameCommand::CreateOffensivePlan`, `EditOffensivePlan` and `DeleteOffensivePlan` carry stable IDs, faction and map coordinates and return typed `OffensivePlanCommandResult` outcomes. Edits retain identity; identical edits are no-ops. Validation precedes allocation/mutation. The source index and allocator are authoritative.

Objective geometry is an open ordered chain of **adjacent microhex centres**, with at least two distinct cells. Every listed coordinate is exactly one objective cell, in stroke order. Later execution must use these cells without a different rasterisation, projection or corridor interpretation. Missing cells, disconnected steps and repeated vertices are rejected. Unit neighbour edges form a planar triangular centre lattice: crossing requires a repeated vertex, so the same rule rejects self-intersections. Negative coordinates are valid. Hostile control, occupancy, terrain traversability, distance and tactical feasibility are not admission rules. UI skipped samples use `MicroHexCoord::line_to`; the resulting complete chain is validated and submitted unchanged. Invalid final samples cannot be confirmed.

Ownership uses explicit operational-execution capability, active same-faction identity and validated HQ/command-host relationships, with no echelon branch. Army, Corps, Division, Brigade and independent Regiment fixtures use the capability-based model; container-only Force is ineligible for operational execution. Effective operational membership may change without replacing identity or administrative parentage. Missing/inactive owners, capability loss and owner/faction mismatch block explicitly and never transfer ownership. Source deletion removes its plan. Owner removal retains blocked authored intent for explicit cleanup; deletion remains available under the original faction. No formation-management mechanics are introduced.

`OffensivePlanStatus` and `OffensivePlanPreview` are read-only derivatives of authority. Current committed resolved source geometry supplies the frontage. Relevant control changes awaiting reconciliation block preview with `SourcePendingProjection`; committed unresolved sources block it with their typed reason. Both suppress direction arrows and stale source cells. Later committed recovery restores preview automatically. The objective stays fixed through every source advance, retreat and recovery until explicitly edited.

A deterministic connector joins the middle ordered source cell to the middle objective cell. It explains general direction, not a route. For explicit source participants, current effective child order and represented manoeuvre-Battalion counts feed the existing integer largest-remainder partitioner for objective-cell preview ranges. This adds no echelon restriction, silently included children or independent subordinate plans.

The existing formation/frontline toolbar offers `Offensive Line`: draw if absent or select if present. Offensive Draw/Edit tools consume pointer input and queue only authoring commands. Fixed objective geometry remains selectable, inspectable, editable and deletable while the source is unresolved. Diamonds distinguish objective cells from the toothed defensive rail; crossed diamonds and blocked text supplement warning colour; dashed arrowheads distinguish direction from executable routes. A Planned objective offers Execute, Edit and Delete; Active offers Pause and Cancel Execution; Paused offers Resume when its source is ready and Cancel Execution; Completed retains inspection, Edit and Delete. Deselect remains available. Editing Active/Paused plans is rejected until execution is cancelled. The inspector names owner/source, objective endpoints/cell count, validity/blocked state and available participant ranges. Preview caches use plan, projection/status, OOB and participation revisions. Hover and inspector reads never call planning or pathfinding; settled frames reuse geometry and text. Four retained mesh layers and the shared UI-scale hit-testing boundary handle presentation.

Creating, editing or inspecting a Planned objective issues no execution orders. Deleting an executing plan first releases only its automatic control. Full-state tests retain the authoring-only invariant for Planned state. Preview validity proves neither reachability nor attack eligibility. No networking, ad-hoc creation, save/load or speculative transport abstraction is added. Future capable battle groups use the same stable formation and effective operational-membership boundary.

### Coordinated offensive execution v2

`SetOffensiveExecution` retains Planned/Active/Paused/Completed and explicit Execute/Pause/Resume/Cancel. Execute snapshots assigned organised combat Battalions and claims control; planning begins on an authoritative tick. Pause releases owned actions; Resume requires a resolved source and capable original owner and explicitly reactivates failed contacts. Cancel returns to Planned with objective and chosen posture intact. Completed stays inspectable; Active/Paused editing still requires cancellation. Serializable `SetOffensivePosture { issuing_faction, plan_id, posture }` selects typed Cautious/Balanced/Aggressive, default Balanced. Wrong-faction/unknown-plan commands reject without mutation; repeated posture choices are no-ops. Posture changes reconsider selection on a tick without changing actual combat mechanics, committed combats or manual orders.

`OffensiveExecution` owns posture, planner revision, phase/suspension, ordered participants, typed roles/decisions, failed-contact coordinates and last planning inputs. These derive serde and participate in authoritative equality. Last inputs are retry history, not a disposable cache: they contain local control/occupancy, organised friendly presence, enemy estimates, relevant combat IDs/participation/active attack power, source effective generation, participant readiness threshold/integer attack contribution/position, membership, engagement and order/intent revisions/statuses. Controller/pending indexes remain simulation-owned. Equal authoritative state, ordered commands, compiled rules and ticks produce equal decisions, including after disposable sector caches are cleared. Render frames, wall clocks, hover, tooltips and inspector polling never influence planning. This preserves multiplayer compatibility without transport, replication, rollback, saves or replay.

Execute retains V1's snapshot: organised combat Battalions actually assigned to the effective source, including those still deploying, sorted by source-cell order, stack slot and UnitId. Contiguous objective responsibilities pair source/objective endpoints by minimum integer displacement. Fixed lanes contain exact initial-position-to-source and source-to-objective centre lines; local coordination never reallocates them. HQs do not participate. Stable FormationId, capabilities and effective operational descendants govern ownership/membership, without Corps identity, nominal-echelon branches, fixed formation sizes or administrative-parent assumptions. A capable future ad-hoc group uses the same planner. Membership/participation loss permanently releases that snapshot participant; later attachments/re-additions are not absorbed. Cancel/Execute deliberately takes a new snapshot. Owner/capability/source failure never transfers ownership.

Each planning revision refreshes lifecycle/manual overrides, then proposes a terrain-aware bounded route to each eligible idle participant's first outstanding objective. Only the next adjacent step is considered. Enemy-occupied next cells become candidates. A primary must advance its own lane; supporters must be adjacent to that target, within one cell of their own lane and within two cells of the primary's source anchor. Existing combat admission checks Organisation, disposition, faction, traversability, adjacency, engagement and capacity. Supporters never path across the frontage to find better odds. Integer attack/defence quality ranks candidates, followed by original frontage order and stable coordinates. Contributor ties prefer the primary, exact lane affinity, nearest frontage order and UnitId. Route search retains existing terrain/elevation costs and deterministic ties. Current commitments continue; a finite posture commitment budget leaves other Battalions holding.

Selected groups enter one existing `issue_attack_order` operation, creating/joining the target's single CombatId with ordinary active/reserve slots, multi-axis pressure, losses, retreat and capacity-safe advance. **Hold** issues no automatic action and retains frontage responsibility. **Attack** is the primary or a peaceful local advance. **Support** fights from its origin using existing `AdvanceIntent::SupportOnly`, contributes through ordinary combat and stays at its origin after victory. The primary uses ordinary `AdvanceOnVictory`. Roles add no damage bonuses, alternative combat engine, formal operational reserve pool or player support-order UI.

`estimate_enemy_strength(faction, target)` returns the narrow `EnemyStrengthEstimate` observation boundary. The sandbox lacks intelligence/visibility, so the adapter currently sees organised target occupants or the target combat's active defenders. Future reconnaissance should replace/refine this adapter and add its local observation revision to planner dependencies; hidden enemy reads must not spread throughout selection. `estimate_friendly_attack` reuses actual admission's active-slot/per-axis limits, Strength-scaled combat aggregation and multi-axis bonus. Immediate reserves add no power. Organisation gates posture eligibility separately. Actual combat currently has no terrain power modifier or Organisation multiplier; terrain affects routes and legality. Estimates select attacks; actual combat still resolves authoritative units through the existing loss formula. Estimates are not victory predictions and omit uncertainty/future reserve promotion.

Version-two `OffensivePlannerRules` are code-owned, following existing combat/deployment conventions. The exact table is in `assets/rules/README.md`: Cautious requires 175% attack/defence and 60% Organisation, commits at most half the snapshot, and selects up to three local attackers; Balanced uses 120%, 40%, three quarters and four; Aggressive uses 85%, 25%, the full snapshot and six. Commitment rounds upward over non-removed participants and counts ongoing automatic actions. Changing posture does not withdraw ongoing commitments. These are separate policy choices, not a combat bonus. Aggressive still rejects ineffective odds and illegal movement.

The local cohesion query examines the six neighbours of the next cell and its origin. Forward entry requires a friendly origin and a friendly-controlled neighbour closer to the fixed source anchor. Already friendly destinations and connected first steps are Supported. Beyond that, two other friendly target neighbours give Supported shoulders; one shoulder or another organised friendly Battalion at/adjacent to the origin is Exposed. With neither, the step is DangerouslyExposed. Cautious accepts Supported; Balanced also Exposed; Aggressive additionally accepts DangerouslyExposed only within two cells of the source anchor. Disconnected/deeper unsupported steps always hold. This is neither global connectivity proof nor supply/pocket/salient analysis. Newly friendly local geometry can improve ordinary V2 coordination independently of the separate V3 breach/commitment state.

Each peaceful automatic destination intent approves **one adjacent step**. Completion returns to formation planning. Unexpected hostile occupancy during the step also returns to the formation rather than submitting an independent attack. Won combat completes the local intent, including supporters at their origins; further advance requires another planning revision. The fixed authored objective remains separate from these short executable intents. Friendly control of every authored objective cell completes and releases execution; no follow-on objective is created.

Matching OffensivePlanId provenance identifies automatic movement/intents. Accepted manual Direct/Group Move/Advance and complete Shift queues override automation; automatic goals never enter manual Shift queues. Re-entry waits until the queue exhausts and requires retained membership. Displacement outside the fixed lane can stall. Replacement movement while engaged retains its rejection rule. Explicit Halt withdraws only that offensive participant from shared combat and cancels its owned intent; manual combat semantics remain unchanged. Pause can release automatic combat before manual repositioning. Defensive automation yields while offensive control is held. Friendly-only HQ movement and hysteresis still derive from frontline/sector responsibility, never local assault roles.

Explicit Attack replaces destination intent only for attackers admitted by the command. Rejected units retain their complete existing queues and offensive combat ownership, including in mixed accepted/rejected batches. Rejection therefore cannot orphan a shared-combat participant from later Pause, Cancel or membership cleanup.

Failed/cancelled local contacts latch their coordinate in authoritative execution: posture changes, recovery and previously holding Battalions cannot recycle them. Failed participants also remain failed. Explicit Pause/Resume clears the latch; Cancel/Execute creates a new snapshot. A routed-only hostile blocker with no admissible defender requires reactivation. Impossible initial routes and rejected estimates hold and reconsider only relevant changed geometry/readiness. Pending source projection suppresses execution until reconciliation; committed unresolved projection/capability loss pauses it. Source recovery requires Resume. Completion takes precedence when all objective cells are already friendly.

Pause/Cancel/delete/completion/removal release only matching automatic movement, intents and attacking participation. Partial withdrawal publishes participant state and releases engagement together. Remaining attackers/defenders and unrelated combats survive. The previous combat-pulse routed-attacker correction and `validate_combat_indexes()` remain intact. Command/tick invalidation includes affected shared-combat units, including paused-time Halt and lifecycle commands.

Planning runs from pending authoritative commands, source/membership/order changes, local movement completion, local combat creation/material participation or power change/resolution, control/occupancy and posture readiness-threshold changes. Coordinate wakeups cover fixed lanes plus their one-cell neighbour shell. Exact input equality suppresses immaterial wakeups before route search or revision changes; post-commit inputs suppress self-generated identical work. There is no full-map scan or global combat-revision dependency. The offensive toolbar adds distinct geometric posture icons, named tooltips and underlined current selection; the inspector shows posture, role counts, failed contacts and planner revision. These are read-only translations of authoritative state plus player command collection.

A nearby nonparticipant recovering into organised combat readiness also notifies the local coordinate dependencies: its presence can change cohesion support or the enemy estimate. Ordinary recovery points below that transition do not wake neighbouring plans. Exact input comparison still suppresses work when an observed change has no planning consequence.

Regressions cover posture/state serialization, estimates/thresholds, two/three-attacker concentration, Hold/Attack/Support, supporter origin preservation, partial routing/Halt/removal, manual queues, Pause/Cancel, victory/defeat, source/capability/membership changes, local/distant event isolation and 500 deterministic ticks with caches cleared. Native UI interaction remains a separate manual check.

Ordinary coordination retains fixed lanes: curved/converging lanes can share capacity or stall, primary-only victory advance can require later local follow-up, and unresolved source projection suspends execution. The V3 extension below adds only local operational reserves, breach security and shallow exploitation. Timed assembly, long-distance concentration, deep exploitation, encirclement/counterattack prediction, strategic AI, reconnaissance uncertainty, ad-hoc creation/dissolution, command effects and networking remain deferred.

### Operational reserves and limited exploitation v3

`OffensiveExecution` additionally owns typed reserve/exploitation policies, selected stable reserve IDs, selection retry inputs, local breach records and commitments. Each participant snapshots its effective subordinate `FormationId` responsibility alongside its fixed lane/objectives. This uses existing capability and effective-membership allocation, not nominal-echelon AI. Removal remains permanent for that execution; later attachments are never silently absorbed. `SetOffensiveReservePolicy` and `SetOffensiveExploitationPolicy` are faction-validated serializable commands. Defaults are Auto reserves and None exploitation. An additional None reserve policy together with None exploitation allows explicit all-forward V2 behavior.

Code-owned `OffensiveOperationalRules` version 3 provides Auto percentages Cautious/Balanced/Aggressive = 30/20/10, explicit 10/20/30 percent targets, three-cell reserve proximity, four retained local breaches, a radius-four responsibility ribbon, two-cell maximum exploitation depth, and posture commitment limits of one/two/three reserves per breach. Integer floor allocation keeps at least one eligible participant outside reserve. Eligibility excludes removed/failed, unorganised and manually controlled participants. Initial selection prefers Organisation, then stable participant order and ID; still-valid selected IDs are retained before filling vacancies. Tiny Organisation changes cannot rotate an established pool.

Uncommitted reserves stay at an already friendly coordinate in their own fixed lane within three cells of a committed responsibility edge. They issue no staging movement and are withheld from ordinary coordination. Material migration can replace a reserve whose location is no longer acceptable; the target can remain underfilled when too few participants are locally selectable. This is a bounded near-front staging foundation, not a rear-area solver. Committed or halted reserves retain identity and their original envelope even if the requested pool shrinks. Pause preserves identity; Cancel resets execution history while retaining policy; completion releases all plan ownership. Manual queues remain authoritative and are never overwritten by reserve selection or cleanup. HQs are excluded from participant snapshots and their friendly-only responsibility/hysteresis solver is unchanged.

Only the common authoritative territorial-entry boundary records actual forward captures with active plan-owned intent. Ordinary entry records LocalSuccess; only combat-advance provenance can become Candidate. Reserve captures cannot create replacement breach anchors. Each breach keeps the original capture, origin, objective, captor, responsibility and a fixed radius-four ribbon clipped to that responsibility's participant lanes. Classification requires the captured cell to remain friendly, an organised surviving member, traversable forward continuation outside the failed-contact latch, and local friendly connectivity from the capture's rear through the original origin to the current committed source frontage, plus another friendly rear neighbour. This is a small local traversal, not global supply tracing.

Securing counts friendly non-rear neighbours no deeper toward the objective and organised same-responsibility support at/adjacent to the evaluated cell. Cautious requires two shoulders; Balanced permits one shoulder or organised support; Aggressive permits a narrower unsupported penetration through depth one while still requiring the friendly connection. At depth two Aggressive also needs a shoulder or support. A secure candidate is Secured, or Exploitable when a nearby ready reserve is available. The typed record retains the blocking reason. With Limited enabled, an unsafe candidate's available captor first attempts one legal adjacent shoulder cell no deeper than the original breach; it is withheld from further ordinary advance while securing. Odds, readiness, group size, admission and failed-contact checks remain in force. None performs no deliberate widening or reserve commitment.

Existing commitments keep priority. At most four breach records rank by objective distance, estimated forward defence, shoulders, support and stable breach ID. A new commitment selects nearby ready idle reserve IDs from the same responsibility, by distance then ID, and requires friendly reachability to the breach. Its immutable envelope contains friendly approach cells in that ribbon and forward cells within two microhexes of the original capture toward the fixed objective. Approach moves are friendly-only. Thereafter each approved adjacent step rechecks local connection, security, estimated odds and ordinary shared-combat admission. A primary advances on victory; supporting participants retain existing SupportOnly behavior. The ordinary posture commitment ceiling also counts these actions. A temporarily full ceiling leaves the commitment waiting.

Commitments retain Committed/Exploiting/Halted/Released state, typed halt reason, maximum observed depth and original breach ID. Later captures and explicit reactivation never rebase the depth budget. Depth/objective limits, failed contact, lost Organisation, unsafe shoulders, disconnection, source suspension, lifecycle commands and manual/member changes halt or release matching actions. Even an active movement/combat is withdrawn if its connection becomes invalid. Failed frontal contacts remain latched: a distinct legal neighbouring breach may use an available reserve, but cannot retry the failed coordinate or recycle the failed participant without explicit reactivation. Cleanup preserves unrelated/manual orders and surviving shared-combat participants.

V3 reuses authoritative pending notifications. Watched coordinates extend fixed lanes with the bounded breach/commitment regions and their one-cell shell; exact local consumed inputs gate classification, widening and exploitation routes. Reserve selection remembers eligibility, readiness, membership, ownership, position and committed source generation. Self-generated intent changes are consumed after publication; new eligibility failures created during coordination remain pending for reconciliation. No frame polling or diagnostic read invokes these solvers. Disposable counters separately measure reserve selection/role writes, breach evaluations/revisions and bounded connection searches/nodes, exploitation reconsiderations/commits/path requests. Historical retry inputs are serialized authority, unlike counters and frontend caches. Equal state, ordered commands and ticks remain deterministic without networking, save/load or replay infrastructure.

A Battalion receives at most one breach commitment per execution. Halted
commitments can resume on their original envelope/depth through explicit
Pause/Resume; the consumed failed-intent revision is acknowledged so an old
terminal failure is not mistaken for a new contact failure. Released commitments
(manual override, policy disable or removal) retain history, return to ordinary
coordination when eligible, and are excluded from selecting a new reserve pool.
Cancel/Execute starts a fresh execution. This prevents policy toggles or manual
movement from silently resetting the limited-depth budget.

### V3 presentation continuity and observation

`GameState::last_committed_front_line_presentation` exposes the historical complete
result and its committed projection revision/effective generation. It reads the
committed record, never the continuation seed or a projection solver. Explicit
source edit/deletion invalidates it; committed unresolved results replace resolved
history. `committed_effective_front_line_result` remains the strict current-authority
boundary, so pending geometry still blocks operational decisions.

The app separates current authority from the presented snapshot. Pending replacement
retains a complete converted generation. Rails, caps, teeth, sector splits, selected
outline and hit tests consume that same presentation. Cached assignment marker
batches survive pending updates. A failed resolved conversion retains the previous
complete same-source presentation and records a diagnostic; a relevant authority
revision permits another attempt. Committed unresolved results clear live markers
and publish the full authored warning chain. A cold pending cache recovers historical
rails/sectors without projection; markers first observed while pending remain absent
until a resolved commit supplies them. Frontline uploads/visibility writes precede
asset events, bounds calculation and visibility propagation. Unchanged paused frames
reuse converted geometry and mesh handles.

`ParticipantRoles` caches only the selected plan's stable UnitIds and published roles
under its revision. Active commitments take E badge precedence; otherwise H/A/S/R
reflect the retained local role. Badge entities are reused, projected through the
common UI-scale boundary and named by hover tooltips. Stacked participants have
separate badge positions; no filled hex overlay is used. Closing/changing the plan
clears highlights; removed/off-map participants cannot be selected or rendered.

Highlight filters preserve ordinary selection. Select Reserve Cohort selects current
`reserves.selected` members intersected with existing, nonremoved, on-map participants,
including committed/exploiting and retained halted reserves. Select Uncommitted
Reserves further requires the waiting Reserve role. Both call the generic local
`MapSelection::select_units` with sorted stable IDs and keep the plan inspector open.
Neither sends a GameCommand, changes membership nor creates a formation. Future
ad-hoc commands may consume this explicit ID selection through the authoritative
command boundary. No nominal-echelon assumption or networking is introduced.

Cached inspector pages expose all retained breaches/commitments within the compact
panel. `OffensiveCommitmentObservation` records eligible/attempted reserve counts
and a typed admission reason during existing simulation work; availability comes
from the last consumed security input. These serializable observations never enter
planner/retry inputs or advance breach planning revisions. They describe the last
admission pass, not a cumulative event log. F3 reports pending retention, conversion
failures, role cache changes and enabled/camera-visible layers. Observation never
runs projection, pathfinding, reserve, breach, exploitation or HQ solvers. Reserve
percentages, staging, combat and depth rules remain unchanged.


### Canonical provisional line authoring

Offensive strokes use exact microhex coordinates and `ech_core::loop_erased_path` to retrace their tail. Defensive freehand and endpoint interpolation use the same helper on exact boundary vertices. A proposed closure, implicit reversal or excessive detour leaves the last valid chain intact. Only an explicit handle adjustment can shorten it. Automatic growth follows both incident ends and stops before a fork or closure. All modes share `validate_front_line_edges` and the existing command boundary. The provisional helper never repairs effective geometry.

[Frontline authoring V2](frontline-authoring-v2.md) describes input, local history, bounds and the admission checks. Edits keep stable source and child IDs. The simulation evaluates an unpublished candidate, preserves the primary lineage and checks exact delegated geometry, existing duty ownership and critical coverage before publication. Reversing canonical endpoint order follows shared geographic contacts. Explicit edits invalidate the old generation even if projection immediately reproduces the new reference. A missing edge matters even when another edge shares its friendly hex. Unsupported multi-component Army responsibility remains unresolved.

### Bounded work and development diagnostics

`GameState::work_diagnostics()` returns disposable cumulative `SimulationWorkDiagnostics`; `since` measures an interval and `reset_work_diagnostics` starts a fresh observation. These counters are excluded from authority, independent between clones, and never read by rules. They count plans checked, revisions and participants visited, targets/groups, estimates/cohesion, route requests and reuse, destination writes/retention, combat/readiness causes, Dijkstra searches/nodes, frontline projections/candidate paths/distance calculations, reconciliation and HQ work. Explicit query work can also be counted; headless measurements keep frontend queries outside their interval. The optional F3 panel reports approximately 64-tick work intervals, frontline render rebuild totals, and the selected formation's HQ diagnostics.

Combat scheduling revisions advance even when the participant geometry and effective power are unchanged. Planner retry history therefore stores the actual consumed combat participation/axis/active-power signature, each participant's exact Strength-scaled integer attack contribution, posture readiness, movement rules/profile, and local terrain/control/occupancy. This is exact combat arithmetic rather than an approximate Strength bucket. Enemy power is still observed through the faction-aware estimator. Ordinary Organisation recovery below a relevant threshold does not enqueue the participant; crossing organised readiness in either direction still wakes nearby plans whose cohesion or enemy estimate depends on it, including an unassigned supporting neighbour fighting outside the lane shell. Combat admission, withdrawal and completion also notify changed origin coordinates, since an unassigned neighbour can become unavailable to the local estimator while its battle target lies outside the watched shell. These are state transitions rather than per-pulse origin notifications. An already committed combat continues under normal combat rules.

A held primary's previous next-step proposal is reused only when its complete local route dependencies and participant state match the retained authoritative inputs. Changed local geometry, movement/contact rules, manual queues, engagement or lifecycle state require a fresh route. Reuse never borrows a supporter's foreign target or changes fixed frontage allocations. The existing greedy commitment and target ranking remain formation-wide, but a local event need not rerun distant lane pathfinding. Repeated combat schedule changes, immaterial attrition and settled state must not rewrite identical destinations or rediscover routes. Terminal failed-contact reason and target latch publish in the same coordination pass, so a later incidental revision is never required to finish that transition. Clearing disposable caches or forcing fresh proposal calculation produces equivalent gameplay decisions in sustained tests.

Frontline profiling also exposed repeated symmetric midpoint-distance calculations across overlapping candidate paths. Each projection now constructs an ephemeral exact integer distance table for its unique candidate edges against the authored reference and current seed, sharing the table when those references are identical. Candidate evaluation uses the same symmetric sum/maximum, safety filters and tie-breaking as direct calculation. The table has no lifetime beyond that solve and cannot preserve hidden continuation history. Candidate path enumeration and projection safety are unchanged.

Resolved presentation geometry is constructed as a complete per-order batch under the committed generation. Adjacent edges share their three-dimensional endpoints and clear all incident terrain at their joins before coverage/sector splitting. Previously each edge chose its own flat height and offset, which could leave visible gaps even while the authoritative chain was connected. Sloped rails, teeth and caps now use the shared geometry, and hit tests consume the same cached batch. Conversion failure cannot publish a partial chain. Presentation reads the committed projection only: a control change can leave reconciliation pending at the end of a movement tick, and previously the frontend could calculate fresh geometry under the retained old generation. Pending projection retains the last complete committed effective presentation until a replacement commits; current-authority queries still block operational decisions. This supersedes the earlier pending-as-warning behavior without displaying speculative geometry. Legitimately unresolved lines retain their established authored warning rail. Presentation never reconciles authority or changes tick order; projection rules and combat/counter layering are not weakened.

`headquarters_positioning_diagnostic(formation)` reads committed full-front or subordinate-sector responsibility, effective generation, current/active/manual destinations, distance outside the acceptable band, hysteresis decision and the last solver observation. It never projects or pathfinds. NoLegalFriendlyDestination and NoReachableFriendlyDestination distinguish candidate legality from route availability. Last outcomes are disposable observations and do not suppress retries. A Corps near a stationary wing can correctly remain inside its band while an advancing subordinate HQ relocates. Existing friendly-only movement, manual override expiry, desired bands and wider acceptable bands are unchanged. An empty pending HQ set now returns immediately; reservation construction for actual solves visits only indexed active movement orders.

The offensive inspector translates retained typed Hold reasons into at most two concise explanations. Rejected-power explanations show the best retained rejected ratio against the actual required posture threshold; Organisation, commitment, failed contact, exposure, manual priority and route/responsibility failures remain distinct. Cautious inactivity is observable without changing its 175% odds, 60% Organisation, 50% commitment or three-unit local limit. These diagnostics retain the V2 posture thresholds; V3 adds separate operational observations without changing combat arithmetic. Pure-Rust authority, stable IDs and effective capability-based membership preserve future multiplayer and ad-hoc formation boundaries.

### Authoritative destination intent, movement plans, and execution

`DestinationIntent` is the durable geographic objective for move-to-contact. It is keyed by stable `UnitId` and retains a destination queue, issue tick, source, revision, and active/waiting/terminal lifecycle independently of both the current executable `MovementPlan` and any `Combat`. The full ordered map retains completed, cancelled, and failed intent history; a separate rebuildable ordered active-intent index alone drives live fixed-tick work. The destination is authoritative, but a projected future path is not.

`IssueAdvanceTo` carries one stable unit ID, one map coordinate, and an append flag. `IssueGroupAreaAdvance` carries a stable unit-ID snapshot, target coordinate, and append flag—not a `FormationId`, dense index, presentation object, future route, or defender snapshot. The group form sorts and deduplicates IDs and reuses the bounded-ring, temporary-slot, deterministic constrained-first allocator. Every assigned combat unit receives its own destination intent and progresses independently, so a blocked unit or one waiting in combat does not stall its peers. Explicit results retain assigned and unassigned IDs for authority checking, sequencing, replay, and partial-result reporting without networking being implemented.

For an accepted contextual combat-unit command, `append = false` replaces the remaining durable destination queue and `append = true` adds the coordinate after its existing tail. Shift-append can promote the remaining waypoints of an active player-authored direct/group Move into the new durable queue. It deliberately never promotes a defensive `FrontLineDeployment` target: a Battalion Shift command overrides that frontline-owned leg, so a friendly defensive destination cannot become an offensive objective or contact waypoint.

The destination planner evaluates the unit's actual coordinate plus current map, control, occupancy, and capacity. Its search can discover a route toward the geographic objective across current hostile occupancy, but it commits only the peaceful prefix before the first hostile-occupied coordinate. It does not preserve a speculative path beyond that contact or embed future defender IDs. Before contact is submitted, occupancy is read again; if the hostile occupant has gone, the intent replans from current state. Empty hostile-controlled terrain remains ordinary capturable movement through the common entry boundary.

At live contact, the current movement leg is cleared and the existing attack-order implementation is submitted exactly once with internal destination-contact provenance. Acceptance creates or joins the indexed combat and moves the intent to `WaitingForCombat`; while the movement leg or combat remains active, the active-intent pass does no repeated route search or attack submission. Defender retreat/defeat victory reactivates the same current destination and performs a wholly fresh plan from the unit's actual post-combat coordinate and current state, including when capacity prevented that attacker from advancing. Once that destination is reached, it is popped and the next appended coordinate becomes current. Attack rejection, attacker failure, combat cancellation, routing, defeat, invalid destination, or no route produces a typed cancelled/failed terminal intent instead of repeating the failed combat; cancellation or failure clears every still-pending queue entry while retaining the terminal record, reason, and historical ultimate destination. Temporary friendly stack-capacity blockage on an already executable leg retains the existing movement plan and its deterministic wait/retry behavior without another route search or contact submission.

The separate explicit movement API remains available through `ReplaceMovementPlan`, `AppendMovementWaypoint`, `ClearMovementPlan`, and `IssueGroupAreaMove`. The group move command carries a stable `UnitId` snapshot, target coordinate, and append flag; it shares the deterministic allocator described above but creates move-only waypoint plans. Issuing an explicit Move cancels an active destination intent, and clear cancels both layers while retaining terminal history. Reservations exist only during command expansion; execution still revalidates capacity.

`IssueAttackOrder` carries only a sorted/deduplicated stable attacker snapshot and target coordinate. A direct `MicroHexCoord -> CombatId` index enforces one active ordinary land combat per target without scanning combats. A compatible later command joins the indexed combat and preserves its start tick; incompatible factions or state are explicit rejections. Ordered creation uses monotonic stable `CombatId` values and every submitted ID is classified as active, reserve, or rejected. Explicit Attack remains the compatibility surface for direct adjacent attacks and uses the same eligibility, joining, resolution, cleanup, and advance code as destination contact. An explicit Attack replaces only admitted attackers' active destination intents; rejected units preserve their queues and ownership. Internal destination-contact provenance preserves the contacting unit's waiting intent. Formation membership never defines the snapshot, so future ad hoc groups, AI, frontlines, and multiplayer hosts submit the same command. Existing `issuing_faction` fields remain claimed gameplay context, distinct from future authenticated player authority; a future host command envelope will authenticate, sequence, and revalidate commands without adding `PlayerId` to every gameplay payload.

`validate_combat_indexes()` checks every active combat ID has an Active record and the matching target index, every target index points back to that active record and coordinate, and the engagement index agrees in both directions with Active/Reserve participants. A unit and a target each map to at most one active combat. Routed, Defeated, Withdrawn and Invalid participants remain historical records without a live engagement; completed combat history must not be referenced by target/engagement indexes. This validator checks index consistency, not readiness, occupancy or the contents of historical records.

Combat pulses calculate participation changes on a local combat copy. `commit_combat_pulse` publishes that record together with removal of matching terminal-participant engagements, then refreshes the released units' recovery and focused order work. It never removes an engagement owned by a different combat. This is part of the authoritative transition, not a repair pass: the former partial-loss path stored a Routed attacker in a still-active shared combat while leaving its engagement indexed. A later unrelated combat completion detected that earlier inconsistency. Admission, pulse commit, offensive withdrawal and finalisation assert index validity in debug builds. Completion still clears only engagements belonging to that combat; partial withdrawal retains other attackers, defenders and unrelated battles. Failed offensive contacts still terminate and require explicit reactivation; releasing a routed participant allows existing recovery eligibility without an automatic attack retry.

Each `CombatParticipant` stores its stable `UnitId`, immutable join origin, optional target-relative `HexDirection`, active/reserve/routed/defeated/withdrawn/invalid state, join tick, command sequence, and advance intent. `AttackAxisMask` uses the low six bits of a `u8`. Stable participant queries are ordered by `UnitId`; reserve promotion uses join tick, command sequence, then ID. The provisional rules allow six active attackers, four active defenders, four active attackers per axis, and bounded additional reserves. Invalid reserves are marked rather than silently omitted.

`CombatRules` centralises the four-tick pulse and reserve interval, capacities, defence floor, organisation scale, strength-loss divisor, multi-axis basis-point table, and advance policy. Only organised active axes count. Two, three, and four-or-more axes apply +1000, +2000, and capped +3000 basis points to aggregate attacker power through saturating integer arithmetic before the existing simultaneous loss formula. This is provisional multi-direction pressure, not a final flanking model; future supply, fatigue, terrain, weather, entrenchment, and command modifiers compose at the same calculation boundary using neutral defaults now.

Attack preview and command admission call the same read-only `GameState` eligibility boundary. Rejections are typed domain values rather than display strings and distinguish unknown or wrong-authority units, non-combat HQs, defeated and routed disposition, insufficient Organisation, active engagement, target incompatibility, adjacency, empty or friendly targets, missing hostile participants, and capacity. Multi-selection evaluation is sorted by `UnitId` and returns one explicit result per submitted stable ID.

All combat termination paths use one finaliser. It marks the historical record complete, removes the `CombatId` from the ordered active set, removes the direct target lookup, and clears engagement entries for active and reserve attackers and defenders, including participants already marked routed, withdrawn, invalid, or defeated. A focused invariant query verifies active-set, target-index, participant, and engagement agreement in tests and debug builds; retained history is never live engagement state.

`OrganisationRecoveryRules` is authoritative pure Rust state. Every four simulation ticks, only stable-ID entries in a `BTreeSet<UnitId>` candidate index are processed. Stationary Active and Routed units recover 2 and 4 Organisation respectively; hostile adjacency applies 5000 basis points, reactivation occurs at 2500 basis points of maximum Organisation, and recovery saturates at maximum. Moving, engaged, defeated, and zero-maximum-Organisation HQ units are excluded. Strength is unchanged. Rule replacement validates the complete policy, returns an explicit changed/no-op/rejected result, and deterministically rebuilds the candidate index after an accepted change. The calculation receives a focused neutral modifier context reserved for future supply, medical, command, fatigue, terrain and weather inputs; no supply value is stored in recovery state.

Defender retreat handles target occupants with combat units before HQs and considers every active attacker origin. Legal adjacent destinations must be friendly-controlled, traversable, and capacity-safe; they rank hostile-adjacency count ascending, minimum separation from attacker origins descending, remaining capacity descending, then coordinate ascending. A unit with no legal friendly retreat is explicitly defeated. Defeat removes its occupancy/contact contribution and active work but retains the authoritative `Unit`, its OOB relationship, and the target as its final coordinate; `is_on_map` makes it absent from map presentation. No surrender, prisoner, isolation, or encirclement rule is inferred from this result. Retreat entries use the common entry boundary with a non-capturing cause. After all retreats/defeats update occupancy and `ContactIndex`, surviving advance-eligible attackers rank primary axis first, then Organisation descending, Strength descending, and stable ID. Both the early no-defender path and the post-loss victory path use the same combat-advance entry and capture result. Command-local capacity accounting plus atomic stack moves prevents overfill or transient mixed occupancy. Excess attackers remain at their origins; no stale movement plan survives combat. A waiting destination intent is resolved separately from each attacker's actual resulting coordinate and may then derive a fresh peaceful leg toward its still-current geographic destination.

An accepted movement plan is keyed by `UnitId` and contains a `VecDeque` of minimal coordinate waypoints with stable entry-cause provenance, at most one calculated active route leg, integer edge progress, issue tick, monotonic revision, status, and optional block reason. The full ordered map retains completed and cancelled history, while a separate ordered `UnitId` index contains only live plans for fixed-tick execution. Ordinary and group plans retain their distinct causes until execution while sharing the same capture capability table. Replacement discards partial edge progress and replans from the current authoritative hex; no between-hex state exists. Appending validates intent after the queue tail but stores no enormous multi-waypoint route. Clearing retains a terminal cancelled plan with an empty queue, removes it from live work, and leaves the coordinate unchanged.

The movement phase visits the live-plan index in ascending `UnitId` order. A unit remains in its origin until an integer edge duration completes, then the common authoritative entry operation moves its stable ID atomically between sorted occupancy stacks, updates hostile-contact indexes and the unit coordinate, and applies the cause/capability capture rule. A newly full or hostile-occupied destination blocks the edge without overlap. Reaching a waypoint pops it and calculates the next leg once. An invalid later waypoint preserves remaining intent in `Blocked` state and requires replacement or clearing; pathfinding is not retried every tick. Frontline capacity/no-route waits instead register deterministic coordinate dependencies and are reconsidered only when relevant occupancy or authoritative frontline inputs change. The shared edge-cost boundary can later accept deterministic roads, weather, supply, fuel, and command-delay modifiers without changing waypoint storage.

Occupancy is rechecked at edge completion. If the next hex is occupied when an edge finishes, the order becomes `Blocked` and is retried each subsequent tick until the hex clears; the unit does not teleport, swap, or overlap an occupant, keeping execution deterministic under contention.

The `ContactFrictionRule` adds a configurable contact penalty (default 8 ticks, i.e. 2 game hours) to an edge's duration when either the origin or the destination of that edge is adjacent to a hostile unit. The penalty is applied once per edge, and an edge's duration is fixed once the edge begins; later edges in the same order recompute contact against the unit's updated position.

Hostile adjacency is served by `ContactIndex`, held in `GameState` and maintained incrementally on unit insert and move. `has_hostile_adjacent(faction, coord)` is an `O(log n)` lookup that never scans all units, and the index uses underflow-safe saturating counters so a misplaced decrement cannot corrupt adjacency state.

HQ safety and frontline defense remain outside move-to-contact. A contextual right-click for an HQ is deliberately routed to the existing friendly-control-only move command and never installs a destination intent. Automatic HQ positioning and frontline deployment likewise create only friendly-only movement plans; neither subsystem can discover contact, submit an attack, or turn a defensive line into offensive execution.

## `ech_app`: Bevy presentation

`ech_app` owns rendering, cameras, lighting, window integration, and input presentation. A single Bevy resource wraps the authoritative `ech_sim::GameState`; terrain rendering reads its core-owned map, and unit presentation reads its simulation-owned units. Rendering components and Bevy types remain inside this crate.

The player HUD has one client-local `HudLayout` authority for retained panel
geometry and visibility. [Operational Command Room V2](operational-command-room-v2.md)
places the OOB on the left and the selected subject on the right when the
logical viewport has room. A single dock switches panes on smaller screens.
The toolbar and commander shelf share the remaining horizontal space. Locate
requests, counter placement and pointer handling consume these same bounds.
Native controls also respect their actual clipping. Hidden views skip
formatting, while reopening uses the existing revision caches. Layout changes
never submit commands or run simulation solvers. Dock width/open preferences
live outside saves in a bounded local file. Session setup clears contextual
references and warning/readout stamps without replacing those preferences.
The retained dossier reads typed personnel, logistics, HQ and command data.
The operations panel reuses the current line, plan and reserve snapshots.
Only the simulation admits a command. Its read-only reserve checks share
validation with designation, release and commitment. All tabs, pages, hover
state, panel positions and counter offsets stay outside saved state.
The [previous HUD report](player-hud-v1.md) records the V1 evidence.

The current startup scene:

- Receives the authoritative radius-10 map containing 331 micro hexes from `ech_core`.
- Treats one micro-hex side as 1.0 Bevy world unit.
- Converts flat-top axial `(q, r)` to the horizontal XZ plane using `x = 1.5q` and `z = sqrt(3) * (r + q/2)`.
- Reuses one custom flat-top hexagonal-column mesh for every tile.
- Converts each authoritative fixed-point elevation to a Bevy `f32` world height only while constructing its column entity, then represents the three terrain classes with shared materials.
- Creates one lightweight cuboid marker for each authoritative unit. Its component stores only `UnitId`; a client-local stable-ID entity index reconciles newly created authoritative units after startup and updates only units whose on-map coordinate or stack/selection presentation actually changed, so runtime Corps HQs appear without making Bevy identity authoritative and route-progress ticks do not revisit unchanged counters. Marker transform and faction material remain derived from `GameState`.
- Positions each marker above the tile's converted authoritative elevation, colors provisional faction A blue and faction B red, and uses a yellow presentation-only selected material.
- Requests a 96-tick reachable-area query for the selected unit and route queries when the hovered destination changes. Reachability bands are batched thin hex-ring meshes. Route layers are created lazily only for validated non-empty indexed geometry, then retain stable mesh handles and update assets in place; an empty layer is hidden without assigning an empty mesh or removing a referenced asset. The selected plan combines its stored authoritative active leg with cached sequential advisory legs for later waypoints. Advisory cache keys include plan, coordinate, occupancy/contact, immutable-map, and movement-rule revisions. Geometry uses the maximum current/preceding/following tile-top height plus clearance, trims the origin outside the counter footprint, shares mitered join vertices, and places markers above the ribbon.
- Uses one `GeneratedGeometry::Empty/NonEmpty(MeshData)` boundary and `ManagedMeshLayer` lifecycle for generated movement, combat, command, preview-frontline, and committed-frontline layers. The previous startup slab-allocator diagnostics were caused by attaching a zero-vertex combat mesh; combat now creates no entity or asset until valid geometry exists. Layers retain one handle, update in place, hide on empty, and never remove an asset still referenced by an entity.
- Uses global ambient light, one directional light, and an angled orthographic camera initially sized to frame the map.
- Disables tonemapping for this minimal scene so no color-grading LUT asset is required.

The dedicated operational-camera plugin owns camera presentation state, its pitch observation in Developer Work / AI, and a configurable settings resource. `WASD` pans in camera-relative horizontal directions, `Q`/`E` orbits around the viewed point, `R` immediately makes the view steeper, `F` immediately makes it shallower, the mouse wheel changes orthographic scale, middle-mouse drag pans, and `Home` restores a sanitized startup view. Keyboard movement and yaw use analytically integrated local velocities for frame-rate-independent easing; pitch directly integrates configured angular speed over frame time so even short input is visible without sacrificing frame-rate independence. Accumulated wheel and pointer deltas are applied directly because Bevy has already accumulated those events for the frame. Pitch is measured above the horizontal map plane, displayed in degrees, and clamped from 25 to 75 degrees; the text is replaced only when its displayed whole-degree value changes. Zoom and camera height are also bounded, and zoom-aware pan speeds keep the orthographic controls comfortable. The effective minimum camera height is the greater of the sanitized configured floor and `MAX_SYNTHETIC_TERRAIN_HEIGHT + 0.5`; with the current 2.2-unit maximum terrain this is at least 2.7 world units. Finite spatial settings are clamped to a conservative 100,000-world-unit magnitude, and the generated transform is validated with a known-valid default fallback, preventing even extreme configuration values from producing a non-finite camera.

The map-selection plugin owns presentation-only hovered/selected coordinates, a `UnitSelection`, separate formation multi-selection and selected-frontline context. Unit IDs stay in a sorted vector with an optional primary ID and faction. Physical battalion and HQ map clicks select UnitIds and open the unit inspector; Ctrl toggles the stable physical identity without resolving an HQ to its formation. An HQ double-click selects its represented FormationId. Holding Ctrl for both clicks adds that command, removes its transient physical HQ selection and preserves unrelated recipients. Formation summaries select their whole formation only through an explicit action or unmodified double-click. Formation selection retains OOB Ctrl multi-selection and canonicalises redundant parent/child selections. The existing active Corps-line assignment gesture has first refusal over ordinary map selection, while dedicated access controls block underlying world input. Only canonical stable IDs cross command boundaries. `UiScaleContext` remains the sole conversion between viewport pixels and authored UI pixels.

After camera transforms propagate, the primary-window cursor ray uses the app-owned height-aware picker. Current projected counter rectangles consume their own pointer events before terrain fallback. Terrain fallback selects or cycles visible physical occupants and focuses the unit inspector; grouped counters open the existing inspector's member browser. Shift-compatible unit selection and drag-box release remain explicit. Replacement box selection deterministically chooses one faction from sorted visible candidates; additive selection accepts only the current faction. Empty ordinary clicks clear incompatible context. Selection queries never mutate `GameState`.

The OOB browser has two cached projections. Command mode follows effective operational parents and normally shows Force, Army, Corps, Division, and independently commandable subordinates; detailed mode follows administrative parentage and exposes organic Regiment and Battalion rows through expansion. Expansion, mode, visibility, integer row scroll position, formation selection, and cached viewport rows are client-local. Hierarchy flattening occurs only when the OOB/operational structure, view mode, expansion state, or filter changes. The stable header and exact-line-height visible-row block then update independently for selection, visibility, and scrolling. Readiness membership for the visible rows is collected in one formation pass and its status text refreshes only when one of those stable units has a relevant focused invalidation. Ordinary formation-row clicks replace formation selection and clear the previous physical roster; Ctrl-row clicks toggle eligible candidates while preserving physical selection. Descendant units are selected only through an explicit action. The row's `[HQ]` area uses the same physical UnitId adapter as the map and inspector: plain click replaces, Ctrl toggles. `Create Corps` and `Form Army` resolve explicit physical HQs and FormationIds through the shared hierarchy adapter, retain every deduplicated source for authoritative validation, and reject incompatible mixtures.

The contextual formation inspector in the command dock uses a presentation-only summary cache. It records its relevant stable unit IDs, then rebuilds only when the selected formation, OOB/operational revision, or one of those unit/HQ states changes. Organic descendant membership comes from administrative hierarchy; attached and detached groups are derived from active operational assignments. Waiting/Moving orders count as moving, Blocked and Engaged count separately, and terminal or absent orders count as idle. It aggregates current and maximum Strength/Organisation from the effective stable-ID membership without making that administrative membership part of combat authority. Future supply presentation can add invalidation reasons without replacing the authoritative OOB.

Visible clock, OOB, inspector, contextual actions, paged Corps/Army cards, battle-marker and combat-detail regions consume pointer input before ordinary map commands. The toolbar owns stable Bevy `Button` entities and one explicit latest-selection context: Hidden, Unit, Formation, Frontline, Combat, Frontline Drawing, or Frontline Editing. The exclusive None/Move/Attack/Frontline Draw/Frontline Edit map tool separates preview ownership from shared authoritative commands: None has no preview but resolves right-click contextually, Move exposes movement/reachability preview and move-only right-click, Attack exposes attack preview/rejection and attack-only right-click, and Draw/Edit owns frontline pointer input. Issued routes and combat arrows remain status geometry. Ordinary selection clears incompatible explicit tools. Runtime Corps cards and all selection/tool/click state remain client-local. The explicit `PostUpdate` schedule orders `MapHoverResolved -> MapToolInputResolved -> SelectionResolved`; visible blockers and active Corps-line assignment consume input before ordinary formation/HQ/unit selection, which precedes contextual right-click collection. This prevents incidental registration order from making one gesture perform both assignment and multi-selection or leak through UI.

Contextual None-mode right-click submits PlayerOrder, with Shift preserving append semantics. Explicit Move and Attack tools remain separate compatibility workflows that constrain command kind and provide their respective previews. Explicit Attack collection evaluates every sorted selected stable ID through `GameState::attack_eligibilities`, submits the exact adjacent snapshot only when at least one is accepted, and rejects HQs. An active contextual advance presents the executable peaceful route plus its ultimate destination, never a guaranteed line through or beyond contact. All accepted commands enter the same deterministic queue boundary. Outside Frontline Draw/Edit, one terrain-anchored marker entity represents each visible active `CombatId`; clicking it changes only client-local `CombatPanelState`.

Combat-panel state is fully client-local: selected `CombatId`, pin, optional completion-retention timer, and visibility. Active selection remains open; an unpinned completed result closes after the configurable three-real-second default; pinned results remain. Close/pin/Escape never mutate authoritative combat history.

Readiness is a presentation view model derived for an exact stable `UnitId` set. Personnel is summed current Strength over summed maximum Strength. Organisation is each unit ratio weighted by maximum Strength, using widened integer basis points. HQ and defeated units are excluded from combat aggregates, routed units remain included and separately counted, equipment is `None`, and effective strength equals personnel while equipment is unavailable. Selection and formation caches rebuild only for membership or dependent-unit invalidation.

Two presentation-only managed layers tint Side A and Side B control at low opacity without replacing terrain materials. A third batched layer consumes the authoritative exact boundary query, deduplicates canonical `PhysicalBoundaryEdge` identities so every shared edge renders once, and follows the greater adjacent elevation with validated clearance. These layers rebuild only for map, control, or presentation-configuration revisions and never upload empty geometry.

The frontline tool retains its draft until command admission. The client queries a faction and control revision index with the current camera and window, then measures distances to projected raised segments. The same complete preview supplies the on-map rails, thin counter overlay and handle hit targets. Toolbar and keyboard confirmation recheck ownership, reference and participation revisions, then validate the retained geometry. A rejected edit keeps its local history. `GameState` exposes its one-order-per-formation index for creation and selection. Editing starts with current committed primary edges when available, otherwise the reference. Coincident map hits prefer the focused owner and then the Army master. Resolved committed rendering and hit testing retain the last complete presented geometry while pending and use current migrated effective geometry after successful conversion while selection remains tied to stable `FrontLineOrderId`, never to a projection object or mesh. A dark faction rail, coverage-coloured inner rail, repeated friendly-facing teeth, selection outline, and selected-assignment markers use a constant set of batched generated-mesh layers rather than entities per edge or unit. The presentation projection cache is keyed by order revision, projection-policy version, and the simulation's focused per-order projection/effective generations, and it prunes deleted entries; geometry and coverage colour share that one current result through an authoritative coverage boundary. Coverage, selected-unit markers, inspector state, sector hover, and the toolbar use focused line inputs; unrelated movement and distant control changes neither reproject nor rebuild selected-line state. If projection is unresolved, the app suppresses stale assignment markers, renders and hit-tests the complete authored chain as a distinct warning rail, and shows the typed reason while Edit/Delete remain available. A later resolved result removes the warning and restores effective rendering without changing selected order identity.

Authoritative deployment is separate from reference/effective geometry. Each active order maintains a versioned manoeuvre roster plus separate capacity-safe target assignments. A Corps order additionally stores sorted/deduplicated stable `FormationId` participation and its own participation revision; no Bevy entity, dense OOB index, screen coordinate, or duplicated Battalion list represents that relationship. Creation snapshots all then-eligible direct effective operational Divisions, Brigades, and independently commandable Regiments by default. `SetFrontLineParticipation` removes/re-adds one still-eligible direct subordinate without changing either administrative parentage or operational attachment. A formation attached after line creation remains unassigned until explicitly added, preventing silent frontage churn.

A non-Corps owner uses the whole usable effective frontage. A Corps owns one normal authored `FrontLineOrder`; its ordered usable chain is partitioned only among the explicit participating formation set. Weight is each participant's represented effective manoeuvre-Battalion count. A versioned integer largest-remainder policy allocates exact slot counts, with stable operational order and then `FormationId` resolving ties. Sectors are contiguous, non-overlapping, preserve parent ordering, and collectively cover the usable chain. A participant allocated no slot receives an explicit zero-length reserve sector. Empty frontage returns every participant as reserve; non-empty frontage with zero total represented strength returns `ZeroTotalManoeuvreStrength`. These sectors are derived/cacheable deployment data, not independently authored or serialized orders.

Within each applicable parent or participating-subordinate sector, ordered effective edges become ordered distinct friendly-side coordinates; only present, traversable coordinates generate slots, and available slots are generated breadth-first so every coordinate receives one Battalion before any receives a second. A participant's Battalions may choose only targets inside that participant's sector; an unassigned formation contributes no weight, sector, claim, route, or pathfinding work. Candidate plans use integer costs and stable coordinate/`UnitId` ties with typed stack capacity. A stable first pass preserves every still-valid target and compatible active route before any remaining unit chooses a slot, so an elastic change paths only displaced or newly unassigned Battalions. Corps partitioning keys the effective geometry generation, exact ordered participating-child/manoeuvre-roster signature, and partition-policy version; the signature itself captures participation changes. The same participant ordering and integer weights therefore migrate across new geometry without left/right swaps. Unit position, Organisation-only changes, newly attached but unassigned formations, and unrelated operational membership do not repartition. Deployment revision advances only for material roster, participation/sector, assignment, or unresolved-state changes.

Movement provenance identifies the owning frontline and deployment revision, allowing direct player movement to override deployment temporarily and deletion/unresolved projection to cancel only plans owned by that line. Routed or engaged units remain associated with a resolved line and visible but may have no target or legal plan. Create, explicit geometry edit, and participation toggle reconcile immediately inside command application; participation removal releases that formation's Corps-line targets, claims, dependencies, and owned routes without moving its Battalions elsewhere or deleting its independent line. Operational invalidation retains only participants that remain eligible direct subordinates, deterministically cleaning up any formation that leaves the Corps while never auto-adding a new attachment. Other focused invalidations reconcile at the next tick boundary. An unresolved projection preserves order/reference intent but clears deployment-derived state and owned movement, then wakes eligible overlapping orders.

Deployment failures have two scheduling classes. Defeated units, units outside the effective operational roster, and invalid ownership cannot participate until order or membership state changes. `NoCapacity`, occupancy-caused `NoRoute`, engagement, routing, and direct/group movement overrides are transient. Capacity and route failures subscribe the order to stable relevant coordinates; a deployment route query is limited to the integer union of start-to-candidate hex corridors with an eight-step lateral-detour allowance, and only traversable friendly-controlled blockers inside that region become retry dependencies. Unit, reservation, combat, readiness, operational-membership, order, and control changes therefore enqueue only affected reconciliation work; a distant blocker cannot wake an unrelated line, and a settled line performs no idle-tick reconciliation. Existing assignments remain valid only while their unit is still in the effective roster, its role is compatible, the target remains usable friendly frontage, capacity is legal, and the unit is already there or retains a matching active frontline-owned plan. Only units that fail those checks enter candidate generation and route search.

Separate authored formation-owned orders may overlap the same physical sector, but an order is never jointly owned and a Battalion is claimed by at most one order. Corps creation, operational attachment, and Corps-line participation changes preserve every subordinate's existing authored order. Overlapping effective operational rosters prefer the deeper current formation, then the lower stable `FrontLineOrderId`; spatial capacity reservations use the same priority. The implemented participation command is deliberately narrow: it toggles an eligible direct Corps subordinate on that Corps's line only. Assignment of unrelated/non-direct formations and joint authorship remain deferred.

`FrontLineCoverageLevel` is a pure integer summary over organised combat Battalions in the order's current roster and distinct effective frontage coordinates: `Blue` at two or more per coordinate, `Green` at one, `Yellow` at three quarters, `Orange` at one half, and `Red` below half. It measures under-command roster readiness rather than immediate deployability: an organised engaged or manually overridden member, or one without a capacity-safe target, still contributes. It is a warning and inspection aid, not a stack-capacity override or combat value. Assignment/detail queries return stable IDs, optional targets, and aligned/en-route/engaged/routed/no-capacity/waiting/unavailable state so presentation can identify units hidden inside map stacks. The model uses formation capabilities and effective parentage rather than special-casing Force, Army, Corps, Division, or the future ad hoc kind. Future hosts can replay the same stable command/order/control state and reproduce the same targets; future supply can modify destination ranking without entering sector intent.

Operational UI styling lives in a client-local theme resource. It centralises panel/button/card/tooltip colours, type and row sizes, spacing, bar/portrait/icon dimensions, tooltip delay, and configurable responsive scale. `UiScaleContext` derives one validated scale for rendering and every manual pointer region. Stable panel, button, tooltip, and Corps-card-track entities are reused. Clicking a Corps-owned line selects the owner `FormationId`, clears generic unit selection rather than copying all descendant `UnitId`s, and retains the line for edit/delete/assignment. Its inspector lists eligible direct subordinates as assigned or unassigned and displays derived sector responsibility; after selecting an eligible subordinate HQ, the toolbar exposes `Assign to Front` or `Remove from Front` from the current participation state. Both that button and the optional Ctrl-click shortcut resolve through the same `SetFrontLineParticipation` constructor. Hover hit testing retains the effective `FrontLineEdge`, maps its friendly frontage position through the derived Corps partition, and calculates owner/echelon, responsible direct subordinate, and current operational—not administrative—command chain without mutation, reconciliation, hierarchy rebuild, or pathfinding. OOB hierarchy, card, frontline-sector, and focused status caches rebuild only for their explicit structural/participation/dependency revisions. No minimap state exists.

Formation commands and offensive lifecycle controls use reusable 44 by 42 UI buttons with fixed 28-pixel geometric stroke icons. Grouped counters, a formation stack with a plus, a fortified rail, and a rail with a projecting arrow identify formation actions. Execute/Resume, Pause, a stop square for Cancel Execution, a pencil for Edit and a bin for Delete remain distinct. These are Bevy UI nodes, independent of font glyphs and simulation state. An outline shows pointer focus/press or current selection, an underline marks selected/current actions, and a slash supplements disabled styling. Existing command handlers, selection rules and hotkeys are unchanged; this does not add keyboard navigation.

The formation bar uses a compact 280-pixel panel instead of the general 820-pixel panel. The selected offensive bar uses three rows within 424 by 192 authored pixels for lifecycle, posture, reserve/exploitation policy, role highlights, reserve selection and paged details; shared width/height helpers supply rendering, tooltip placement and scaled map-pointer exclusion. Hidden buttons do not occupy layout space. Tooltips include the action name, description, current unavailability reason and existing shortcut where applicable. Cancel explicitly preserves the authored objective; Delete removes it. Lifecycle visibility and source warnings come from authoritative read-only state, while hover, marks, tooltip delay and icon geometry remain presentation only. Source/plan and OOB revisions refresh availability independently of pointer activity. Headless button tests exercise dispatch, lifecycle visibility, disabled clicks, geometry bounds, responsive hit regions and unchanged simulation state during tooltip activity; native visual/pointer checks remain separate.

Presentation systems that mutably query the same common Bevy component type declare explicit disjointness. In particular, the combat arrow batch and combat detail panel both mutate `Visibility`, so their queries use reciprocal `With<CombatBatch>/Without<CombatDetailPanel>` and `With<CombatDetailPanel>/Without<CombatBatch>` filters. A headless `App::update` test exercises Bevy's runtime query validation, which normal Rust compilation cannot detect.

The movement-presentation plugin caches pure-Rust query results but stores no authoritative movement state. A small stable set of batched layers covers preview, selected active/queued/marker/blocked geometry, selected-formation routes, and subdued local routes; it never creates an entity per segment. `AllLocallyControlledActiveOrders` is the provisional client-local visibility policy: the selected unit shows its full chain, selected-formation units may receive medium emphasis, and other locally controlled active orders retain subdued active legs after deselection. Both factions are locally controlled in the current sandbox. `SelectedOnly` and `SelectedFormation` remain supported policy boundaries, and future ownership/intelligence inputs can hide unauthorized plans without changing authoritative orders.

Counter presentation remains client-local. Tactical groups partition physical battalions by occupied microhex, faction, type and exclusive activity. Physical HQs retain individual command-tab faces and readable labels derived from their own formation. Macro mode hides these faces and draws one force total for every known occupied macro/faction: unique local combat battalions plus a separate physical-HQ count. Effective formation fractions remain in the existing inspector's local browser. The retained macro pool follows actual source keys and projects fixed loaded-footprint anchors; optional labels and HQs no longer suppress occupied areas. The same current-frame mode and rectangles drive drawing and clicks. Hover is a delayed non-interactive three-line hint, with dismissal latched until target re-entry. Group and overflow inspection uses paged rows in the existing inspector viewport, with explicit local-member and whole-formation actions. Accepted faction faces, original symbols and tactical readiness calculations remain unchanged. See [inspector-first counters and macro totals](inspector-macro-totals-v1.md) for current semantics, verification and limits; the [original counter milestone](tactical-operational-counter-ui-v1.md) and [readability correction](counter-readability-v1.md) retain their historical evidence.

Selecting an HQ unit, or focusing its formation, creates one stable batched dotted-line layer. For a Corps the source is strictly its own physical HQ and targets are the physical HQs of direct effective operational Divisions, Brigades, and independently commandable Regiments. Non-Corps formations retain reporting-Battalion links. Roster rebuilds require formation, OOB, or operational-membership changes; focused invalidations compare only the selected source and cached target `UnitId` coordinates, so moving one endpoint rebuilds geometry without rebuilding the roster and unrelated movement/clock changes do no work. Geometry is client-local, terrain-clear, counter-trimmed, and managed through the shared hide/reuse lifecycle.

The clock plugin owns only execution-control state and presentation; authoritative time stays in `ech_sim`. Its `ClockControl` resource starts paused at Speed 1 and holds the selected `SpeedLevel` and an integer-nanosecond real-time accumulator. Pause state and selected speed are application controls and never replace the authoritative elapsed tick. Each frame a pure fixed-step function converts the frame delta into a whole number of ticks: it adds delta nanoseconds to the accumulator, consumes whole ticks up to a per-frame cap (`MAX_TICKS_PER_FRAME = 96`), retains the fractional remainder, and clamps the accumulator to a 2-second ceiling to prevent a permanent spiral at high speed. The driver then calls `SimulationResource::advance_one_tick()` once per consumed tick, so identical accumulated real time produces identical authoritative ticks regardless of how frames were partitioned (subject to the documented cap). Frame delta is never passed into the simulation.

The provisional speed mapping is 1, 4, 12, 32, and 96 ticks per real second for Speed 1 through Speed 5. Keyboard and clock-button input remains client-local. Gameplay input from toolbar, keyboard, map, and frontline tools is collected after the current frame's authoritative phase, then applied together at the next deterministic command boundary before fixed-step advancement. This one-frame command seam makes input ordering explicit and future command-envelope compatible. Commands may be applied while paused, but paused time advances no plan. Camera startup and `Home` reset derive pitch directly from the sanitized configured maximum; normal pitch clamping and controls remain unchanged.

Clock controls are native Bevy buttons carrying typed actions, so `Interaction::Pressed` follows responsive UI scaling and DPI without duplicating visual hit boxes. Every remaining manual hit region consults `UiScaleContext` before resolving hover, primary-click, drag, or right-click input, so rendered panels, projected markers, and their pointer regions remain aligned across responsive scales and do not leak commands to the map beneath them.

The height-aware picker first clips the downward ray to the minimum and maximum authoritative tile-top heights. It projects that finite segment into fractional axial coordinates, adds a one-cell footprint margin, clips the rectangle to cached authoritative map bounds, and rejects any corridor wider than 12 coordinates on either axis. It then performs coordinate lookups only inside that corridor, ignores absent coordinates, intersects each present tile's horizontal top plane, and checks the hit point against the exact flat-top hex footprint. The nearest positive intersection wins; an exact distance tie uses ascending `(q, r)` coordinate order. Runtime work is `O(C)` for `C` corridor coordinates, with `C <= 144`, independent of total map tile count. The current camera's 25-degree minimum pitch and 1.85-world-unit terrain-height range normally produce a much smaller corridor. This avoids a physics engine, colliders, a picking plugin, and a full per-frame scan or raycast of all 331 tiles.

Nonvisual tests cover deterministic core coordinates and map generation, OOB/effective traversal and Brigade composition, dedicated runtime Corps-HQ identity/placement, HQ movement/combat exclusion/positioning/manual hysteresis, single/double-click selection, contextual order collection, explicit Corps-line participation/cleanup/sector weighting, unified entry and capture, indexed movement/combat/recovery work, frontline topology/projection/deployment/retry behavior, generated-mesh lifecycles, focused presentation invalidation, command-boundary ordering, and scaled UI hit regions. They do not replace native visual and pointer verification.

The development-facing window title is isolated in the `product` module as `Project Echelon`. This temporary title does not affect crate names or stable data formats and can be replaced after public branding is decided.

Bevy is pinned at the workspace level to the 0.19 release and is enabled only by `ech_app`. The selected features cover the current windowed PBR renderer and its minimal built-in text UI without adding physics, a separate UI framework, GIS, or third-party picking.

## `ech_mapgen`: offline tooling

`ech_mapgen` is the boundary for future offline map-generation work. It currently prints a clear GIS-not-implemented message, includes the `ech_core` version in that message, and exits successfully. It has no GIS dependency and performs no ingestion or file generation.

## Determinism boundary

### Effective frontage topology

Stabilisation contact audits capture the already-enumerated local boundary and
its eligibility decisions during reconciliation in a disposable per-order
`FrontContactAudit`. Queries only read that last observation: clearing diagnostics
returns unavailable and never runs discovery. Observations carry topology/control
generations and distinguish pending history from current authority.

Local contact means an owning-faction cell adjacent to a present non-owner cell
(including neutral control) inside the existing bounded discovery neighbourhood.
Owned responsibility is narrower: exact committed contact and its authorised
local replacements, plus safe projected responsibility. The legacy/cold fallback
uses the projected primary span, secondary open spans between first/last
prior-overlap edges, and locally related closed cycles. Contacts outside those spans receive
`OutsidePrimarySpan`/`OutsideRetainedSpan`; unrelated components receive
`NoLocalLineage`. Invalid local graphs and unresolved topology have separate
rejection reasons. Continuation rejection, component validation and the original
single-chain projection rejection are recorded separately. Search-neighbourhood
inclusion alone is not ownership; audit observations never grant responsibility.

Frontage geometry never depends on staffing, routing, reserve withholding or
offensive roles. Understaffed/empty containment retains the complete component;
cohorts, targets and coverage warnings express allocation separately.

The app records physical edge IDs submitted to the base ownership mesh and
compares them with cached hit segments and committed audit observations. `F3`
draws offset diagnostic witnesses (dashes for local contacts, bars for owned
contact, crosses for omissions); `F4` dumps edge/component IDs and typed reasons,
including historical-only display edges. These are presentation-only layers,
excluded from ordinary picking. Pending snapshots remain historical observations,
not speculative contact or planner inputs.

Complete conversion requires one finite, non-degenerate segment per edge with
identical shared-corner coordinates, including the closing seam. Any failure
retains the whole last complete presentation. Corner height includes all three
incident terrain tiles, even at an open endpoint, so the third tile cannot bury
an endpoint join. During selected-front inspection, idle battle-label backing
transmits more of the underlying rail; text and active label priority remain
unchanged. Native camera/counter occlusion remains a visual playtest concern.

See [stabilisation evidence](frontage-topology-v1-stabilisation-report.md) for
coverage counts, negative tests, work measurements and verification.

An **authored frontline** remains one `FrontLineOrder`: the player's reference
chain, owner and intent. **Effective frontage topology** is separate authority in
`ech_sim`, built by `frontline/topology.rs`, `frontline/continuation.rs` and
`frontline/component_validation.rs`, and integrated with deployment in
`state/frontage_topology.rs`. It contains ordinary open chains, inland closed
contact cycles, and boundary-anchored open containment, simultaneously when
required. **Supply access** is separate opt-in authority; neither contact
cycles nor boundary termination imply isolation, surrender, combat penalties or
automated pocket reduction. This completion changes topology, not gameplay policy.

`FrontBoundaryAnchor` records a typed `PlayableMap` sealing boundary, exact
`BoundaryEndpoint`, canonical external `PhysicalBoundaryEdge`, present inside
coordinate and outward `HexDirection`. Local lattice inversion examines only
the three incident cells and proves that the outside tile is absent, including
at the coordinate domain limit. A present untraversable tile is not an absence
witness. Future sealing types require actual domain data; no coastline or neutral
border is invented. An anchored component remains `Open`, with two distinct
endpoints and only actual contact edges. Its external witness is never a combat
rail or hit segment; anchors are endpoint evidence, not a supply-isolation claim.

`FrontComponentId` is a monotonic ID scoped by its authored order. The allocator,
last valid lineage, component birth parents, ordered vertices, cycle seam,
primary ID, boundary anchors, contact-replacement parents and defensive UnitId
cohorts participate in equality and serde. Split matching uses inherited contact
as well as physical overlap, kind continuity, local distance, stable IDs and
deterministic candidate order. A proven open primary descendant retains source
identity even when a larger secondary owns more old edges. Other children use
the strongest-continuity match; new children receive fresh IDs. Merges retain
the unambiguous primary where applicable and retire losing IDs without recycling.
Explicit authored edits retain the existing primary source ID but reseed its
geometry from the new authored reference. Old secondary geometry/lineage and
pending contact replacements are cleared, preserving the monotonic allocator
without reacquiring old pockets. Exhaustion fails closed.

Cycle traversal starts from deterministic exact corner identities. Reconciliation
keeps the first surviving edge in the previous cyclic order and its direction;
only loss of every anchor uses canonical fallback. Ordered polygon area and the
edge's friendly-side centre classify the **local interior side** as controlled by
a faction, neutral, or mixed. This is not a flood fill of the enclosed territory.

Before each control publication, exact contact replacement compares the six
incident edges under old and new control. Removed owned contacts are deleted;
new contacts inherit their deterministic component parents only when **all**
removed contact was owned by that order. The rule applies through the shared
ordinary movement/combat entry boundary and explicit authoritative control changes.
It never acquires an unchanged neighbouring edge merely because it is nearby.
A partial replacement marks continuation incomplete and defers responsibility
to the existing projector. This conservative rule avoids giving one formation
its neighbour's span. Every ordered change updates an authoritative pending
ledger, separate from the complete committed topology used for historical display.

The source's previous committed geometry is compared symmetrically with **all**
its inherited descendants using the existing four-microhex local-deviation limit.
Comparing only the new main child would wrongly treat a large split-off pocket
as lost continuity. Each successful generation rebases this history, allowing
accumulated manoeuvre beyond the original search radius and authored length
without allowing an unbounded one-generation jump. A safe existing projection's
open continuation is preferred. Otherwise primary selection requires inherited
source contact and unambiguous endpoint continuity, preferring retained authored
responsibility endpoints over map-termination endpoints before displacement and
inherited overlap. Closed components and slices of locally closed contact cannot
become the primary continuation. Ambiguity does not silently transfer an offensive.

Runtime legacy/cold projection still enumerates a conservative eight-cell
neighbourhood with its exact integer filters and scoring. Its authored endpoint
and six-times-authored length limits do not permanently clip proven accumulated
contact continuation. Four-cell topology discovery follows the current owned
frontier and retained components. When exact continuation is unavailable, the
legacy secondary-open overlap clipping and closed local-continuation rules remain.
Changed-control admission currently checks order frontiers using local edge
identities; it does not scan all map cells or units. The existing per-order control
invalidation does not yet have a global formation spatial index. A settled tick
performs no topology work. Oversized explicit diagnostic projection policies keep
their separate whole-boundary query; passive F3/F4 queries never invoke it.

The compatibility `EffectiveFrontLineResult` and its geometry generation describe
the primary source. `EffectiveFrontageTopology::generation` describes the complete
component set. Current topology is accessible only with a current committed
projection stamp. Pending updates retain the last complete display snapshot;
they do not make historical geometry available to planning. A committed primary
failure clears live topology/deployment and publishes the existing authored warning
geometry, retaining lineage only for recovery. If a formerly open main contact
closes with no safe open continuation, it cannot be promoted from a pocket arc.
`validate_component` requires nonempty, unique physical contact edges, exact
non-repeating vertices and complete seams, current owning/opposing control, and
canonical endpoint anchors. Candidate ID zero is legal before lineage allocation.
An invalid independent secondary candidate is rejected **in full**, including a
candidate duplicating already accepted contact; valid primary and other components
can publish together. Invalid primary geometry rejects the generation. Inconsistent
frontier/current contact or ambiguous source continuation rejects that continuation
attempt; without a safe fallback, the whole order becomes unresolved. Invalid
owner/reference/policy and identity exhaustion cannot be bypassed by history.
This separates candidate-local failure from generation-wide authority failure.
Local secondary rejection/disappearance does not blank a valid main component. Projection,
topology and defensive reconciliation complete within the same authoritative
command/tick boundary before presentation can observe them.

Deployment keeps the existing primary ranges and legal targets. Secondary cohorts
prefer already assigned units, then nearby available units with stable-ID ties.
The provisional budget is a quarter of the eligible roster (at least one if two
or more Battalions exist), shared among secondary components. The target is one
Battalion per six frontage positions, subject to that budget. Active offensive
participants, manual queues and engagements are not silently commandeered.
Open boundary containment uses the same budget and ownership rules as closed
containment; insufficient available strength can leave a component uncovered.
Geometry remains complete independently of these allocation decisions. Each component's
cohort receives integer-weighted contiguous subordinate sectors from its stable
seam, using FormationId and effective membership; the normal capacity-safe,
friendly-only route allocator still executes deployment. No new echelon branch or
formation-creation command is introduced.

Offensive plans retain an explicit source component. A change of primary lineage
blocks/suspends the plan. Secondary opposing contact cells are authoritative
planner inputs, excluded from automatic lanes and breakthrough steps; automatic
actions newly facing that contact are withdrawn with complete combat-index cleanup.
Controller identity, manual orders, failed-contact latches and breach depth remain
intact. Reserves retain their existing primary-front availability rule. An owner
HQ continues to use its primary responsibility; a subordinate mainly responsible
for a pocket uses its component sector. Existing friendly-only movement and HQ
hysteresis apply.

The app converts every component into one cached committed batch. Rendering,
hover/hit geometry, sector marks and local component highlighting use that batch;
failure to convert one component retains the whole previous batch. Closed rails
share their final/first corner and have ordinary joins, with no artificial endpoint
markers. Boundary-anchored open components use their real endpoint caps; no
external sealing witness is inserted into render or hit geometry. Bracket keys cycle component highlights; clicking any component selects
its authored order. Inspector/F3 observations never invoke topology solvers.
Disposable counters measure examined boundary edges, incident control-edge checks,
frontier writes, symmetric continuation comparisons, discoveries/rebuilds, lineage
pair comparisons, split/merge operations and responsibility writes. F4 includes
boundary identities, continuation and projection rejection reasons, and component
admission failures. Continuation reasons distinguish incomplete responsibility
replacement, new span admitted by projection, excessive local change, invalid
current contact, absent open primary and ambiguous primary. They are disposable
observations, never eligibility or retry authority.
See the [completion report](frontage-topology-v1-completion-report.md)
and [original report](frontage-topology-v1-report.md).

Authoritative outcomes must be reproducible from authoritative inputs in `ech_core` and `ech_sim`. Iteration and boundary tie rules that can affect outcomes require explicit ordering. Presentation may convert coordinates to floating-point world positions, choose materials, create Bevy entities, and remember current UI selection, but those values are visual only and must not feed back into simulation decisions.

The current terrain generator and its tile values are deterministic authoritative demonstration data in `ech_core`. Runtime units and roles, occupancy and territorial control, placement and entry results, formation/OOB/operational relationships, runtime Corps/HQ identity and creation results, manual HQ destination preference, HQ-position policy results, travel ticks and movement plans, destination objectives and lifecycle, combat/recovery state, frontline reference intent, stable-`FormationId` participation, deployment responsibility, simulation time, commands, contact friction, and hostile adjacency are authoritative in `ech_sim`. Stable IDs, sorted inputs, integer score tuples, deterministic allocation, and serialized relationship records preserve a future authenticated multiplayer command-envelope seam without adding `PlayerId` to every gameplay payload. Advance commands carry only stable unit IDs, map coordinates, and append intent; authoritative current state determines contact, so client cursor occupancy, projected future routes, and future defender identities never become command truth. Frontline continuation seeds/generations, committed resolved/unresolved results and their projection revision stamps participate in authoritative equality. Pending work and retry subscriptions remain simulation-owned. Subordinate-sector, route-search, contact, presentation, and private dense-OOB indexes are rebuildable derivatives. Reproducing history from an unretained sequence of control changes is not reconstruction from current state: any future authoritative snapshot must preserve continuation memory. This memory contains stable IDs and integer geometry, without Bevy or UI data.

Material colors, meshes, world/UI conversion, picking, lighting, highlights, Bevy entities, selected `FormationId`/`UnitId` values, selected-frontline and hover targets, counter hover timers and pointer positions, map tool, frontline stroke context, effective-line/sector/command-line render caches, tooltip strings, bottom-card nodes, inspector focus/tabs, summary and row caches, OOB expansion/mode/scroll/visibility, debug-overlay visibility, panel layout, pause/speed controls, real-time accumulation, and clock widgets remain client-local presentation concerns in `ech_app`. They do not enter authoritative hashes or future replication. The same authoritative scenario and ordered commands therefore reproduce Corps/HQ identity and placement, hierarchy, participation, HQ movement plans, and frontage allocation without screen coordinates, pointer values, tooltip text, allocation addresses, Bevy lifetimes, or platform memory layout.

Apart from transactional creation of Corps, Armies and Army Groups, reviewed handoffs and explicit frontline participation, general OOB editing, arbitrary operational reassignment, assignment of unrelated/non-direct formations, arbitrary ad hoc battlegroups, Corps deletion/management, independent player support-attack orders, player withdrawal, joint ownership, advanced offensive/battle-plan automation beyond bounded local coordination, formation operational reserves and shallow secured-breach exploitation, detailed frontage combat effects, artillery, armour/piercing, entrenchment, leaders, command bonuses/range, radio/staff/destruction effects, fog of war, smooth interpolation, zones of control, roads/rail, weather, objectives, victory, supply, AI, networking, rollback, saves, and equipment are deferred. Destination intent is only a deterministic per-unit/group-area execution primitive toward explicit geographic coordinates; local coordinated execution composes this primitive without introducing general operational or strategic AI. Current frontline deployment performs defensive positioning only: `FrontLineOrder effective sector -> optional participating Corps-subordinate partition -> effective manoeuvre roster -> sector-constrained friendly assignment -> existing movement plans`, while HQ automation positions physical HQs behind the relevant responsibility through normal movement. It never attacks or moves HQs onto the line. Existing deeper authored orders retain precedence. Future roads, supply, and communications may enter HQ candidate scoring through a separate policy/query boundary; none is stored in HQ preference, movement, destination intent, participation, frontline intent, or sector weight today.


## Defensive Operations V1.1 responsibility and execution

`DefensiveOperation` retains intent, continuity observations, threat epochs,
response budgets, participant snapshots and exact retry inputs in `ech_sim`.
The version-2 policy permits bounded 32-tick friendly response routes. Local
continuity assessment observes owned positions and immediate shoulders, with
radius-3 friendly-connection searches; absence of a rear anchor is geometric
information only. Severity declines through retained quiet timers. Corridor
restoration/widening still uses the existing faction-aware power estimators and
ordinary explicitly scoped Offensive Execution. An accepted player edit of a
scoped objective makes it player-owned, preventing later defensive cancellation.

`CreateDefensiveFrontLineOrder` is an explicit additive migration boundary. It
creates a normal source and enables Standard Defence. Legacy
`CreateFrontLineOrder` stays passive, and old serialized defensive intent lacking
policy migrates to Hold. No existing scenario is silently rewritten.

Preserve Line and Hold do not authorise automatic withdrawal. Only the explicit
serializable `AllowLocalWithdrawal` policy enables the existing bounded fallback
candidate search. A separately authored and executed fallback remains an explicit
player action.

The opt-in V3 defensive encounters construct ordinary OOB/control/placement data
over the unchanged imported map, author one defensive sector and admit a finite
Side B advance script at tick zero. All later movement, combat and defensive
decisions use normal simulation ticks. `apply_faction_command` checks the caller's
faction before existing command admission; the encounter player is Side A and the
ordinary sandbox remains unrestricted. Passive trace data is disposable. See
[the encounter guide](defensive-encounter-v1.md).

`FallbackPlanId`, `FallbackPlan`, `FallbackSegment`, lifecycle/reason types and
`CreateFallbackLine` / `EditFallbackLine` / `SetFallbackExecution` are serializable
stable-ID authority. The source owner admits a participant snapshot, groups it by
current direct operational responsibility, preserves existing frontage ordering,
and partitions rear cells into contiguous weighted segments. No fallback
algorithm branches on nominal echelon. Only the owning formation may author the
plan; a subordinate inspecting that source sees the explicit parent scope.

Fallback cells are rear-position intent, not synthesized territorial boundary
edges. Existing contact components remain complete and independent of staffing.
The first version rejects multi-component admission and suspends on a split;
a merge alone does not resume execution. Before defence runs, pending fallback
work validates ownership, membership, topology and conflicts. Manual participants
are released, surplus can fill missing targets within its existing segment, and
insufficient coverage suspends visibly. One moving unit per segment prepares
anchors; further movement waits for neighbour anchors. Established positions
replace old execution responsibility progressively. The completed plan retains
rear positions for ordinary defence assessment and suppresses old forward
re-deployment. Normal territorial entry and combat remain the only capture path.

HQ facing references are a responsibility input to the existing HQ positioning
solver, never published as contact topology. Established rear anchors and plan
revisions wake that solver. The fallback planner never orders an HQ as a combat
participant or issues its movement directly.

Coordinate watches, source notifications, exact retained input equality and
indexed active movement drive retries. Player-offensive creation/deletion wakes
affected sources explicitly, including when the player plan is merely Planned.
Counters for continuity evaluations, fallback candidates, route requests,
reconsiderations and admitted responsibilities are disposable diagnostics.
Frontend inspection runs no projection, routing or planner solver.

The Bevy panel owns selection, draft strokes, buttons and complete generated mesh
layers only. Actual control changes cross `GameCommand`. See the
[V1.1 report](defensive-operations-v1.1.md) for verification and bounds.

## Operational Cohesion V1.2

Coverage is independent of contact topology and responsibility. The passive
`frontage_coverage_observation` derives bounded, apportioned defensive-power windows
from committed responsibility, target assignments, physical readiness and accepted
friendly routes. It never runs projection or pathfinding. The previous density
summary remains a density summary; the defensive inspector labels actual coverage
separately and has an optional deficit overlay. Versioned simulation rules own
span/load tuning, including the three-window maximum per battalion.

The existing defensive worker repairs actual absence before reserve replenishment.
Candidate donor removal must preserve every supported window's minimum physical
cover and cannot worsen a deficit. A retained `CoverageAssignment` survives the
short response lifecycle, with explicit release on invalidation, displacement or
accepted ownership transfer. This preserves useful duties without creating stale
controllers. Reserve percentages remain targets, not authority to leave gaps.

An ordered `OperationalReintegration` queue consumes existing lifecycle/readiness
notifications using stable UnitIds and current resolved source authority. It
notifies the existing owners/planners, excludes manual queues and preserves valid
explicit/automatic intent. Completed offensive history no longer reserves its
source; planned/paused player intent still does. There is no global idle scan or
additional HQ order engine. Retention expiry explicitly publishes release work.

`SupersedeFallbackLine` admits a fresh proposal before marking its predecessor
Superseded and switching the current-source index. Historical plan IDs, original
geometry and established participants remain queryable. Only old-ID automatic
routes are cancelled. Local target and route watches expose compromise reasons;
immediate destination-only notifications stop stale work without invoking route
solvers. Current topology remains the authority for successor admission.

`OffensiveEnemyHandling` is serializable plan policy. Plan-scoped local tasks keep
explicit participant snapshots and monotonic task IDs while retaining immutable
main objectives/lanes. Bounded local geometric separation can justify Hold-based
containment or reduction using ordinary Offensive Execution. The narrow secondary
target exception requires a retained reduction task and current component identity;
it does not transfer general offensive lineage or exploitation. Task completion
publishes reintegration and may create a bounded friendly bridge back to a fixed
lane. Failed-contact latches and original depth budgets survive this process.

All of these decisions live in pure Rust authority. Bevy queues policies and
supersession and presents passive state. No nominal-echelon switch, supply,
surrender effect, full-map per-tick planner or networking was added. See the
[V1.2 guide](operational-cohesion-v1.2.md) for bounds, evidence and limitations.

Standard startup and its retained territorial boundary are documented in [independent startup correction](independent-startup.md). Manual Create Corps accepts same-faction loose roots, or formations under a common administrative Army/Force in other scenarios; operational attachments preserve all administrative parents. Form Army can create a root Army without a Force and retains mandatory Army-to-Corps delegation.


## V1.3 command presentation and delegated frontage

`ArmyDelegation` retains exact ordered Corps scopes, prior valid scopes and the parent topology generation in authoritative state. Canonical authored orientation precedes geographic ordering; initial allocation weights ready and total combat-derived summary power. Parent topology events preserve surviving sector boundaries. A delegated child consumes its exact parent span through the existing complete geometry validators and stable primary lineage instead of independently extending contact across a sibling boundary. Multi-component or unresolved parent responsibility fails closed. Ordinary Army sources continue to own no Battalion execution.

`ReconsiderArmyResponsibility` is an explicit transaction. It can shift one adjacent indivisible frontage group from a deficient Corps to a sibling with sufficient assigned-power surplus; local post-change validation rejects a new or worse Critical gap. It does not transfer units or continuously repartition on readiness changes. `army_frontage_audit` reads committed scopes and cached hierarchical coverage summaries without running projection or movement solvers. Deliberately relinquished fallback frontage is absent from current sector ownership.

Bevy derives HQ echelon marks from formation metadata, retains physical HQ entities, and caches selected Army/Corps sector geometry from the same complete shared frontend projection used for rendering/hit tests. Stable-ID colour, ticks, labels, hover text and coverage displays are presentation only. Coverage cache watches include relevant departing and arriving units. Reserve inspection derives available power from cached combat-derived participant summaries. See [the completion report](command-presentation-frontage-v1.3.md).
