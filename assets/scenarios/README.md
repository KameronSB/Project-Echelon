# Scenario assets

Project Echelon constructs its unit rosters and initial orders in Rust. The
checked-in [Northern Italy V2 package](northern_italy/README.md) supplies imported
terrain and stored macro membership; the Original scenario uses generated
synthetic terrain. Runtime loading never launches the offline GIS compiler.

The playable prototype constructs its scenario in code. Each faction receives
three standard Infantry Divisions, each containing three manoeuvre Regiments of
three manoeuvre Battalions (`3 × 3 = 9`), one independently commandable three-Battalion Regiment,
and one independently commandable four-Battalion Infantry Brigade containing
two Regiments of two Battalions. The independent Regiment, Brigade and three Divisions
each have a distinct physical movable HQ, producing thirty-four
combat Battalions and five HQs per faction. Corps and Armies are created explicitly
at runtime, rather than preinstalled. Nine/four are available prototype
manoeuvre strengths rather than permanent all-forward layouts; HQs are excluded
and support elements are not modelled. Original startup deliberately contains no
demonstration frontlines. Northern Italy starts paused with an opposing pair of
Division-owned defensive lines for its local battle.
The optional deterministic Division-owned demonstration-line installer is
reserved for focused tests and development tools. Original scenario deployment
responsibilities come from player-authored orders; the Italy builder creates
its initial lines through the ordinary authoritative command boundary.

## Macro unit overview

The zoom-based overview is a read-only presentation of this scenario's current
occupancy and effective OOB, not a second scenario roster. Northern Italy uses
the loaded V2 cell-to-macro membership (including 23..217-member partial/full
parents); the Original map uses its existing 61-cell synthetic partition.

Separate faction summaries count each physical on-map combat Battalion once
under its effective Division or appropriate independent formation. `6/9` means
six local members out of nine current known on-map members, including reserves;
HQs are a separate physical count and never enter that fraction. Reassignment,
movement, removal and visibility changes invalidate the shared cache. Hidden
factions are omitted and unknown denominators remain unknown.

Badge and breakdown selection reuse existing OOB/inspector behavior without
orders, local command-roster filtering or implicit camera movement. Auto zoom
uses projected-size hysteresis, with explicit Macro/Micro overrides. Terrain-only
display hides tint without changing ownership or assets. See the
[overview guide and verification report](../../docs/zoom-macro-unit-overview-v1.md).

## Runtime command and order boundaries

At runtime, Ctrl-based formation selection can submit the one narrow
transactional Corps-creation command. Canonicalisation retains a selected
ancestor and removes redundant administrative/current-operational descendants.
The new stable Corps makes those formations direct operational children while
their administrative parents remain unchanged and allocates one dedicated
physical Corps HQ with its own stable `UnitId`; no subordinate HQ is borrowed,
shared, consumed, or duplicated. Initial placement first prefers a friendly,
traversable, capacity-safe rear cell in the Corps `4–8`-microhex band, then
minimises summed distance to selected subordinate HQ coordinates and uses stable
coordinate order for the final tie. If no boundary/rear-band candidate exists,
that same stable subordinate-centrality ordering supplies a legal friendly
fallback. Only the absence of every legal cell rejects the entire command,
without a formation, HQ, assignment, or card leak. Save files are absent, so no
migration path exists for the superseded borrowed-host prototype state.

Several formation-owned orders may cover the same physical sector, but scenario
data does not merge them or assign joint ownership. A new Corps frontline takes
a default snapshot of all then-eligible direct operational Division, Brigade,
and independent-Regiment `FormationId`s. That explicit participation is separate
from Corps attachment: a formation attached later remains frontline-unassigned
until the player selects its HQ in the selected Corps-line context and uses
`Assign to Front`; `Remove from Front` reverses it. Ctrl-clicking the eligible
HQ is an optional shortcut to the same authoritative command. Removing
participation leaves both administrative and operational parentage intact,
releases that Corps line's sector/claims/routes, contributes no weight, and does
not delete the formation's own line or move its Battalions elsewhere. A
participant that leaves Corps command is pruned deterministically; re-adding an
eligible HQ repartitions the remaining complete line by the existing integer
rules. The authored reference chain remains distinct from its derived effective
current-boundary geometry. A private last-valid chain seeds deterministic
four-microhex-bounded local following, while an eight-microhex authored
along-front endpoint leash prevents gradual responsibility drift. Successive
ordinary advances and retreats can migrate effective Corps sectors without
rewriting scenario/order
intent. Focused dependency regions move with that valid geometry and retain an
authored recovery corridor; distant control, occupancy, and unit movement do no
projection work. An unresolved projection exposes no retained effective
frontage, releases claims/routes, and renders the full authored chain as a typed
warning rail. A later nearby coherent boundary may resolve it automatically.
Frontline hover presentation derives the authored owner,
echelon, current operational command chain, and Corps-sector responsibility from
the order and derived partition without storing UI text or geometry in the
scenario.
Assignment of unrelated/non-direct formations, general strategic AI, supply,
networking, runtime Army Group/ad hoc creation and save files remain deferred.
Runtime Corps/Army creation and bounded formation execution use existing
authoritative commands; the macro overview does not extend them. Per-unit/group-area destination-intent
move-to-contact is code-owned: accepted normal right-click replaces the durable
geographic queue, Shift appends, contact victory resumes the current entry before
later entries, and cancellation/failure clears the remaining queue. A Battalion
Shift command overrides a defensive frontline leg rather than turning that
scenario/deployment target into an advance objective. The macro overview stores
no projected route, future defender identity or formation attack intent.

A no-retreat `Defeated` unit remains an authoritative `Unit` with the same stable
OOB relationship and final coordinate, while leaving occupancy and on-map
presentation. Scenario data does not reinterpret that terminal prototype state
as deletion, surrender, prisoners, isolation, or encirclement; those systems are
not implemented.
