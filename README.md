# Project Echelon

With Rust 1.97.1 or newer installed, run this command from the repository root to open the main menu.

```powershell
cargo run -p ech_app --locked
```

For a first game, open **Scenarios**, select **Free Play** in Northern Italy,
choose Country A or Country B and select **Human vs AI** to face the other
country. Choose **Human vs human** for the default manual sandbox. Press
**Start Game**, then **Resume**. Both theatre scenarios
require the validated Northern Italy V3 runtime files. A fresh clone needs a
local installation. [V3 package setup](docs/northern-italy-v3-package.md)

[Production guide](docs/production-formation-ux-v1-1.md) · [Five minutes with Formation Designer V2](docs/formation-designer-v2.md)

In **Northern Italy Free Play**, click **Production** on the top strip or press **P**.
Release a supply factory, create an equipment line and assign the factory.
Select a unit or formation and choose **Equipment** to review shortages and
set replacement priorities. The [Equipment and Production V1 guide](docs/equipment-production-v1.md)
includes ten playable examples and their expected results.

Click **Unit Template** or press **F2**. Choose a Regiment, Brigade or Division
from the country library. Drag or roll up the designer to give map orders.
Time follows the clock. Save a version, duplicate it to compare costs and use
**Menu → Save Game** to keep the library. Designs do not raise units.
Try the twelve [guided starts](docs/formation-designer-v2.md#guided-practice)
under **Scenarios → Developer / Legacy → Gameplay review → Formation Designer V2**.

With artillery selected, right-click a gold battle marker to request
indirect fire. Use **Attack only** for adjacent direct combat. Left-click a
battle label to inspect it. **Halt** withdraws selected attackers in place.
Use **Resume plan** to return them to automation.

For a faster move behind the front, select a unit or command, press **B**
and right-click friendly ground. Battalions trade organisation for speed
and hold after reassembly. Press **B** again for normal marches and attacks.
[Strategic Redeployment V1](docs/strategic-redeployment-v1.md) includes
eight guided exercises, from a two-Battalion race to moving an Army.

To try a mixed force, open **Scenarios → Developer / Legacy → Gameplay
review → Specialised Battalion Roles V1**. Choose **Guided play** to
compare scouts, armour and infantry or **Free play** to experiment with
the same roster. The [eight exercises](docs/specialised-battalion-roles-v1.md)
also show how to lend a scout and transfer the last Corps out of an Army.
Ordinary Free Play keeps its original roster.

For fire support, open **Scenarios → Developer / Legacy → Gameplay review
→ Artillery and Fire Support V1**. Start **Battalion organisation** for
a fresh manual sandbox with guns on both sides. Select a light artillery
counter to see its range and fire controls. The [ten guided exercises](docs/artillery-fire-support-v1.md)
also cover reserve loans, transport, ammunition and saving a live battle.

For anti-tank guns, combat engineers and anti-air units, open **Scenarios
→ Developer / Legacy → Gameplay review → Combat Support V2**. Choose
**Mixed support Division → Free play** for a fresh manual game or
**Anti-tank support comparison → Guided play** to see what changes when
you release a manual hold. The [nine exercises](docs/combat-support-v2.md)
use both countries’ physical units. Air-defence ratings are for inspection
until there is an air combat system.

**[Presentation Scalability V2](docs/presentation-scalability-v2.md)** follows
the mouse wheel from individual Battalions and HQs through Regiment, Division,
Corps and Regional views. Click a counted stack to choose the exact units.
Try the [five-minute guided check](docs/presentation-scalability-v2.md#five-minute-guided-check)
to practise selecting a shared HQ, promoting it and lending a Battalion.

**[Player Command Authority V1](docs/player-command-authority-v1.md)** lets you
take direct control of a Division on a front. Double-click its HQ and
right-click a hostile hex. Resume the clock to march and fight. Accepted
members hold after arrival. **Resume plan** returns them to available duties.
Choose **Guided play** on a supported gameplay review for on-map coaching.

To try an assigned Division or lend Battalions,
open **Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1.2**.
The eight openings include the 3rd Division under Corps 2 near Piacenza,
two ways to advance on the same objective, and a transfer during a march.
See the [V1.2 acceptance report](docs/tactical-formation-ai-v12-acceptance.md)
for physical captures, replay checks and timings.

To [try live command changes, rapid borders and point advances](docs/tactical-formation-ai-v11.md),
open **Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1.1**.
Five paused openings cover moving Divisions, border drawing, Army Groups,
Piacenza reserves and an advance into enemy territory. See the
[V1.1 acceptance report](docs/tactical-formation-ai-v11-acceptance.md) for paired tests and measurements.

For the [Tactical Formation AI V1 walkthrough](docs/tactical-formation-ai-v1.md),
choose **Developer / Legacy → Gameplay review · Free Play → Tactical Formation AI V1**.
Try a Regiment advance, a Brigade approach, a Division in combat, Army
creation over two active Corps or the 2nd Division rear-support investigation.
The [acceptance report](docs/tactical-formation-ai-v1-acceptance.md) includes
native play, save continuation and paired performance measurements.

For the [15-minute command check](docs/command-ux-v11.md), choose **Scenarios →
Developer / Legacy → Gameplay review · Free Play → Command UX V1.1**. Search
by scenario key or expand a category. **F1** shows the current instructions
and **Next test** opens the next brief. The [V1.1 verification report](docs/command-ux-v11-acceptance.md)
covers physical deployment, transfer, Army movement and paired measurements.

Press **F1** for command controls. Follow the [20-minute player check and
extended testing guide](docs/command-ux-performance-v1.md) for HQ selection,
formation marches, reporting changes, temporary loans, multiple fronts and
opponent takeover. The [verification report](docs/command-ux-performance-v1-acceptance.md)
includes native screenshots, release measurements and known limitations.

In a new AI game, choose a **force posture** to set how much advantage the
opponent needs before attacking. Balanced is the default. For an Army or
Corps, read the ratio beneath its name or open **Inspect → Operations →
Force assessment**. Local opportunities, supply and reserve duties can make
the situation very different from the total headcount.
[Try the six V3.1 reviews](docs/operational-ai-v31.md).

To draw a frontline, select an eligible command and choose **Draw front**.
Drag with **Freehand**, click two points with **Endpoints**, or click once with
**Automatic**. Review the highlighted chain before confirming.
[Frontline controls, editing and Free Play checks](docs/frontline-authoring-v2.md)

For help managing an assigned operation, select a formation and open **Inspect →
Commander intelligence**. Choose **Assisted**, advance the clock and review the
recommendation. **Delegated** uses only the permissions enabled for that command.
Every formation starts in **Manual**. The [Free Play walkthrough](docs/operational-command-intelligence-v1.md)
includes a launch command for two active offensives and a Corps reserve.

Project Echelon is the development name for a top-down 3D operational wargame written in Rust. Authoritative game logic is kept independent of its Bevy presentation layer.

The public title is undecided. Current candidates are:

- Iron Echelon
- Echelon: Iron Front

These candidates are provisional and are not used in package names, stable APIs, save formats, or asset formats.

## Current status

**Northern Italy — Free Play** starts paused. Both countries have finite
personnel reserves, supply and independent formations. In **Human vs AI**,
use **AI** to inspect the opponent's last decision and next review.
Pausing and choosing **Country → Take over** ends AI control for this game.
The manual sandbox allows local country switching. Neither mode has a deadline.
Direct launch uses `--scenario=free-play` and accepts `--faction=b`.
Set `$env:ECH_FREE_PLAY_OPPONENT='1'` in PowerShell for a fresh AI game.
[Starting forces and balances](docs/northern-italy-free-play.md)

Select an Army and use **Show Corps** to switch between its Corps while
keeping the parent in view. **Inspect → Operations** shows who actually
joined an offensive, what they are doing and why they may have stopped.
In [Operational AI V2](docs/operational-ai-v2-dynamic-frontlines.md) a
verified open primary can keep fighting when a separate pocket forms.
Use **Show** on the pocket and Corps rows to compare responsibilities.
Defenders warn about approaching concentrations and prioritise confirmed
breakthroughs. After securing an objective the computer can leave one
Corps holding while the other advances.

Open **Scenarios → Developer / Legacy → Gameplay review** to start at
the Milan split, a stalled advance, a breakthrough or an AI decision.
Each opening pauses in ordinary Free Play. Use **Next sectors** to reach
later Corps, then **Inspect Corps** to review its orders.

Try **Assign the first pocket** for an independent command. Open
**Inspect → Operations → Review mission**, check the highlighted edges
and proposed formation, then **Confirm mission**. Containment holds the
friendly perimeter. Choose **Plan reduction** first to authorise attacks
inside the pocket. **Detached northern front** shows a separate open span.
In **Stalled advance**, use **Review recovery** to find the failed contact
and consider an alternate approach for a blocked Battalion. New AI games
can now assign containment and reconsider stalled approaches.
[V3 walkthrough, screenshots and verification](docs/operational-ai-v3.md)
· [Independent replay and profiling report](docs/operational-ai-v3-verification.md)

[V2.1 walkthrough, native captures and measurements](docs/operational-ai-v2.1-stabilisation.md)
· [V2 player checklist](docs/operational-ai-v2-player-checklist.md)

**Northern Italy — Defence of Piacenza** puts you in command of the defender
against the existing supply-aware opponent. Open the mission briefing for the
hold condition and deadline. Its direct launch is `--scenario=italy-v3-logistics`.
Earlier encounters and feature demos are available under **Developer / Legacy**.
[Scenario browser and saved identities](docs/scenario-browser-v1.md)

**Countries and National Resources V1** adds country-owned manpower, finite national
supply and saved civilian and military factory counts. Open **Countries and National
Resources** in Developer / Legacy or use the `countries` CLI alias. The two
prototype countries share the existing Northern Italy V2 map. See the
[sandbox walkthrough and country schema](docs/countries-national-resources-v1.md).

**Personnel and Command Sandbox v1** adds finite typed reserves, conserved
casualties and replacements, persistent named commanders and validated HQ
assignment on unchanged Northern Italy V2 terrain. Start it with
`.\tools\launch_personnel_command.ps1`; its build, saves and preferences are
separate from ordinary play. Normal sessions control one explicit faction;
labelled sandbox controls permit side switching. See the
[personnel and command guide](docs/personnel-command-usability-v1.md) for rules,
compatibility, the playtest route and verification status.

The strategic strip shows the controlled country, available manpower, deployed
personnel, national supply and factory capacity. Hover a counter or focus it
with Tab for exact figures. Click it or press Enter to open the country panel.
In new **Northern Italy Free Play** sessions, **Supply & industry** assigns
military factories to national supply. Four factories start at 600 points each
per game day. The [sustainability guide](docs/free-play-sustainability-v1.md)
covers the two controls, shortages, older saves and a short playtest.

Open **Independent Commands** in the HUD or **Independent** on the shelf.
The compact tray includes commands with existing duties. Ctrl-select two
independent Corps and choose **Form Army** to review their retained duties.
Use **Locate** to find one command or **Assign** to select a superior.
**Organise** opens assignment and acknowledgement controls. Free Play starts
with 78 physical units across the two countries. The personnel sandbox has 82.

Select a single Battalion and click **Detach to independence** in **Overview**.
Check the review, then **Confirm**. Use **Return to organic command** to rejoin
its original formation. The [command interface guide](docs/command-interface-oob-v3.md)
covers the four Order of Battle views, Army creation, drag-and-drop, the Corps
chooser, shortcuts and a screenshot walkthrough.

To build and open the new **Battle Groups and Supply - Guided Sandbox**, run
`.\tools\launch_battle_groups_supply.ps1`.
The helper avoids the full project drive and also configures this checkout's
plain Cargo output. See the [launch fix and five guided checks](docs/battle-groups-supply-demo.md).

The presentation layer targets **Bevy 0.20.0** with Rust **1.97.1 or newer**.
The engine migration preserves the existing HUD and pure-Rust simulation.
See the [migration and verification report](docs/bevy-0.20-migration.md) for
isolated build/launch commands, parity evidence and remaining acceptance checks,
and [UI readiness](docs/bevy-ui-readiness.md) for a separate screen-modernization
proposal.
**Temporary Battle Groups and Attach/Detach v1** names an existing command host
and borrows individual Battalions through the effective operational graph.
Ctrl-select Battalions, preview the full host roster and required handoffs, then
confirm. Manage loans in the host inspector and issue its existing operations.
See the [isolated launch, five play checks and verification](docs/temporary-battle-groups-v1.md)
for tick expiry, ownership-safe return and save compatibility.

**Supply-aware Opponent and Logistics Encounter v1** adds one opt-in Playable V3
encounter and a toggleable cached Supply view. Use the isolated
[`tools/launch_logistics_encounter.ps1`](tools/launch_logistics_encounter.ps1)
launch after building as described in the
[player checks, policy/save contract and verification report](docs/logistics-encounter-v1.md).
The commander consumes completed own stock/demand/refill observations through
existing commands; sources remain abstractions and capture grants no production.
Existing scenarios, supply rules and save identities retain their behavior.

**River Crossing Mechanics v1** adds versioned shared-edge movement costs and
per-attacker combat penalties in one labelled V3 sandbox. Launch with
`cargo run -p ech_app -- --scenario=italy-v3-rivers`, or use **Main Menu ->
Scenarios -> Developer / Legacy -> Northern Italy V3 - River Crossing Sandbox v1 -> Start Game**.
The [scenario browser](docs/scenario-browser-v1.md) keeps Load separate and
preserves live sessions on Back. See the [rules](docs/river-crossing-mechanics-v1.md),
[Corps/Army controls](docs/hierarchy-river-compatibility-v1.md), and
[delivery verification](docs/river-crossing-v1-delivery.md).

**[Operational Command Room V2](docs/operational-command-room-v2.md)** keeps national
accounts and map views at the top, with the Order of Battle on the left and a
contextual inspector on the right. Smaller windows share one dock. Select an
Army or Corps card to give orders above the shelf. **Panels** toggles the
docks, **Menu** includes Save and Load, and **F3** opens diagnostics.

**[Live Command Reorganisation and Operational Handoff V1](docs/live-command-handoff-v1.md)**
adds reviewed transfers during operations, independent Corps and Battalions,
and explicit changes to Corps and Army frontage. Use **Organise** to compare
command strength with the numbers on frontage, in defence and in an attack.
**Join operation** admits a reinforcement. **Remove from operation** leaves
the reporting line intact. Combat, relocation or replacement coverage can
defer a request. You can save, inspect and cancel it while waiting.

**[Command Interaction and Reinforcement V3](docs/command-reinforcement-v3.md)**
lets you reinforce an Army while its plan runs. Select a free Division in
**Independent Commands**, right-click the Army card, choose a Corps and
confirm. The Army gains the battalions and keeps its objective and sectors.
Use **Inspect** on the Division for its actual duty and **Join frontline**
where available. Use **Join operation** to add it to an existing attack.

**Save/Load v1** adds named **Save Game** and **Load Game** controls, including
loading from the main menu after restarting the app. Loads validate full
simulation state and matching immutable assets, then restore paused at the saved
tick. See the [player workflow, format, measurements and verification](docs/save-load-v1.md).

**Objective-driven Frontline Orders v1** adds explicit Hold and Capture and Hold
tasks to existing frontline operations. The separate Northern Italy V2 workflow
launches with `cargo run -p ech_app -- --scenario=italy-objectives`.
See the [objective workflow and authority contract](docs/objective-driven-frontline-orders-v1.md).

**Playable Opponent Encounter v1** is a separate Northern Italy V2 scenario:
`cargo run -p ech_app -- --scenario=italy-encounter`.
Play Side A, deny the marked objective to a recurring Side B commander, and use
**Restart encounter** for a fresh paused session. See the
[encounter rules, controls and verification](docs/playable-opponent-encounter-v1.md).

Developer / Legacy retains **Northern Italy V2** with hybrid terrain, native-source
cover/elevation, stored radius-eight macro membership and optional fitted rivers
along shared hex edges. Games start paused with a fresh local battle. Run
`cargo run -p ech_app --locked` **from the repository root**, then open **Scenarios**
and choose a theatre or legacy scenario. Original and every existing Italy scenario
retain their CLI aliases and saved identities.
V3 loads the separately generated modern map with a configurable experimental
urban preset, major-city labels, lake names and per-cell 2020 population.
See the [V3 terrain guide](docs/northern-italy-v3.md).
Return to Menu (or Esc) discards
a battle with confirmation. Direct launches remain `-- --scenario=original` and
`-- --scenario=italy`; existing probe paths remain available. See the
[V2 import and verification report](docs/northern-italy-v2.md) and the
[original menu/session report](docs/scenario-menu-northern-italy-v1.md).

**Zoom-based Macro Unit Overview V1** replaces ordinary counters with cached,
clickable faction summaries as the camera zooms out. It uses current V2 macro
membership and effective formation membership, reports Battalions and physical
HQs separately, and offers explicit Auto/Macro/Micro modes plus terrain-only
display. A Division's `6/9` badge means six local Battalions out of nine current
on-map members, including reserves, not strength or readiness. See the
[overview guide, screenshots and verification report](docs/zoom-macro-unit-overview-v1.md).

**[Manual orders](docs/player-command-authority-v1.md)** use left-click
for selection and right-click for movement. Click an HQ once for the physical
HQ or twice for its command. Shift-right-click queues a march. Use the OOB for
commands without a physical HQ. Right-click near enemy territory to assemble
behind contact, or across the line for a local advance. Ctrl-right-click a
portrait or HQ to change command, or a friendly line to review joining it.
**V** leaves the frontline. **U** unassigns the reporting command.

Green on the Army and Corps balance bar shows available local attack. Red
shows the upper estimate of opposing defence. The centre tick marks parity.
Choose **Developer / Legacy → Gameplay review → Formation movement and command** for
paused Free Play openings, including a live Army and Corps HQ deployment.
See the [acceptance report](docs/formation-movement-v1-2-acceptance.md) for
native screenshots, replay checks and measurements.

Operational Command & Reserve Cohesion V1.3 adds transactional **Form Army**, mandatory Corps delegation, formation reserve designation, Critical-gap repair explanations, and offensive culmination/reorganisation. The prototype now has three Infantry Divisions per side. See the [V1.3 implementation and verification report](docs/operational-command-reserve-v1.3.md).

Operational Cohesion V1.2 distinguishes actual local coverage from frontline
density, repairs real gaps before replenishing reserve targets, and reintegrates
units after temporary work. Fallback lines are selectable and can be superseded;
compromised destinations suspend movement. Offensive plans now offer Objective
Priority, Balanced and Reduction Priority for bounded local enemy handling while
retaining the main objective. See the [V1.2 guide and completion report](docs/operational-cohesion-v1.2.md).

Defensive Operations V1.1 adds a mouse-driven panel for selected formations,
HQs and frontlines. New interactively authored frontage uses Standard Defence:
Balanced posture, Auto reserve, counterattacks allowed and Preserve Line.
Hold and Preserve Line prevent automatic fallback. The explicit **Allow local
withdrawal** policy permits the existing bounded fallback planner; authored fallback lines move
participants in physical waves. Local continuity warnings are geometric, not
supply isolation. See the [V1.1 guide and completion report](docs/defensive-operations-v1.1.md).
F5-F9 remain optional development shortcuts. Commands apply while paused;
movement and planning require the simulation clock to run.

For a repeatable defensive encounter on the existing Northern Italy V3 package:
`cargo run -p ech_app -- --scenario=italy-v3-defence-adequate`.
Use `italy-v3-defence-gap` or `italy-v3-defence-overextended` for reachable
reinforcement and insufficient-force cases. Each starts paused with Side A under
player control and a finite ordinary-command Side B opening. **Restart encounter**
restores the same initial state. See [encounter semantics, traces and verification](docs/defensive-encounter-v1.md).

Frontage Topology V1 derives ordinary open fronts, inland closed contact cycles,
and open containment anchored to the playable-map boundary from one authored
frontline. Exact local contact history preserves responsibility through accumulated
advances and large splits while offensive execution remains on its open primary
lineage. Sealing boundaries add no fake contact edges or supply/pocket-reduction
rules. Bracket keys cycle component highlights. See the
[completion report](docs/frontage-topology-v1-completion-report.md) and the original
[implementation report](docs/frontage-topology-v1-report.md).

Frontage inspection also has a passive contact-coverage audit: select a frontline
and press `F3` for dashed local-contact witnesses, owned bars and omission crosses;
`F4` prints exact edge/component IDs and rejection reasons. See the
[topology stabilisation report](docs/frontage-topology-v1-stabilisation-report.md).

The repository currently contains:

- A four-crate Cargo workspace with a committed dependency lockfile.
- Engine-independent micro-hex coordinates with full-range `u64` distance, checked and stably ordered neighbour/ring/radius enumeration, exact integer-rounded lines, and serialization.
- An exact deterministic synthetic partition of micro hexes into 61-cell, radius-4 macro regions, with checked coordinate-producing APIs at `i32` boundaries. Northern Italy V2 uses its separate stored radius-eight membership: 16 parents with 23..217 active children, including clipped macros.
- An authoritative `ech_core` micro-hex map with ordered unique tiles, minimal terrain classes, fixed-point elevation, traversability, and a deterministic radius-10 synthetic-map generator.
- A pure-Rust `ech_sim` runtime layer with stable unit and formation identities, typed deterministic stack capacity/load/cost queries, a validated flat authoritative Order of Battle, deterministic weighted movement planning, and authoritative replace/append/clear/group-area waypoint commands with explicit results. Movement-plan history remains queryable while a separate ordered active-plan index keeps fixed-tick work proportional to live plans. Each faction has three standard Infantry Divisions, each built from three manoeuvre Regiments of three manoeuvre Battalions (`3 × 3 = 9`); each side also has a separate independently commandable three-Battalion Regiment and a separate independently commandable four-Battalion Brigade arranged as two Regiments of two Battalions. These are prototype templates: the nine Battalions in each Division and four Brigade Battalions are available manoeuvre strength, not permanent all-forward requirements, and no support-unit model is implied.
- Authoritative `DestinationIntent` advance-to orders for contextual single-unit and group-area movement-to-contact. The durable record keeps stable unit IDs and geographic destinations separate from the current executable `MovementPlan` and any `Combat`; deterministic current-state planning commits only the peaceful prefix before first hostile occupancy, uses the existing combat implementation at contact, and derives a fresh route after victory instead of retaining speculative path state.
- Authoritative adjacent-only attack commands using exact stable-`UnitId` snapshots, monotonically allocated `CombatId` values, direct one-combat-per-target indexing, multi-axis active/reserve participation, one-hour deterministic integer combat pulses, retreat/defeat, and capacity-safe automatic advance.
- One authoritative read-only attack-eligibility query shared by preview and command validation, with structured rejection reasons for disposition, Organisation, engagement, target, adjacency, authority, and participation capacity.
- Deterministic post-combat Organisation recovery over four-tick hourly pulses. Active stationary units recover 2 points, routed stationary units recover 4, hostile adjacency applies a 5000-basis-point modifier, and routed survivors reactivate at 25% of maximum Organisation. Moving, engaged, defeated, and zero-Organisation HQ profiles do not recover. In personnel-disabled sessions Strength never recovers; personnel-enabled replacements update derived Strength, while leadership staffing scales ordinary Organisation recovery. Recovery-rule replacement validates the complete policy, distinguishes a change from a no-op or rejection, and rebuilds the indexed candidate set when accepted.
- Authoritative per-coordinate Neutral/Controlled territorial state with stable iteration and focused revision. All runtime coordinate entry shares one cause-aware occupancy/contact/control boundary: organised combat Battalions claim neutral or hostile territory when legally entering through ordinary movement, group movement, or combat advance; HQs, frontline-deploying units, and retreating Routed units do not. Formation-owned frontlines retain validated authored reference sectors and derive deterministic effective boundary chains from exact integer corner topology. An authoritative last-valid projection seed lets the effective line follow coherent nearby advances and retreats by at most four microhexes per reprojection. Exact contact replacement preserves accumulated owned responsibility through splits, with symmetric local continuity across all source descendants. The existing authored endpoint and length limits remain on the legacy/cold projection path; they do not permanently clip proven continuation. Unchanged neighbouring contact is not acquired. Focused dependencies use both the migrated seed corridor and authored recovery region; a settled unresolved line can recover through a later safe authored projection without deleting or rewriting its order. Selected operationally capable Army, Corps, and Division commands can create a frontline or focus the one they already own; line length is independent of available unit count.
- Every frontline maintains a versioned manoeuvre roster separate from capacity-safe target assignments. A non-Corps roster follows the owner's current effective operational-descendant combat Battalions; a Corps roster is filtered through that order's explicit stable-`FormationId` participant set. Create and explicit edit commands reconcile immediately when applied; control, OOB, readiness, combat, manual-order, participation, and occupancy invalidations reconcile at the next deterministic tick boundary. Existing valid targets and matching routes are retained, while coordinate-indexed capacity and no-route dependencies wake only affected orders. A Corps still authors one normal frontline order: its effective frontage is divided into derived contiguous participating-subordinate sectors by integer largest-remainder allocation weighted by each participant's effective manoeuvre-Battalion count. Optional scenario demonstration lines remain available to tests/tools but are disabled in normal startup so they cannot silently claim a formation or its battalions.
- A Bevy 0.20 presentation prototype showing a radius-10 map of 331 raised flat-top hexes.
- `ech_app` converts authoritative fixed-point elevations into Bevy world heights, then renders deterministic plains, hills, and mountains with shared materials, lighting, and an angled orthographic camera.
- Operational-map camera controls for panning, zooming, rotating, immediately changing the viewing angle, dragging, and resetting the view, with bounded configuration and an effective camera floor at least 0.5 world units above the highest synthetic terrain.
- Seventy-eight lightweight startup counters derived from authoritative units: sixty-eight infantry Battalions and ten physical HQs. Each side begins with three independent Divisions, one independent Brigade and one independent Regiment, each with its own HQ. There is no startup Force, Army or Corps grouping or HQ. Runtime Create Corps and Form Army allocate real stable HQ units and reconcile their counters after successful commands.
- Height-aware mouse hover, click, Shift-click, and drag-box selection against authoritative raised tile tops, with sorted same-faction unit selection, distinct tile/unit highlights, and development coordinate, elevation, and unit readouts.
- A command-oriented, collapsible OOB browser showing Force, Army, Corps, Division, and independently commandable formations, with a separate formation inspector, Ctrl-based formation multi-selection, explicit descendant-unit selection, independent HQ selection, cached viewport rows, and `O` visibility control. Two or more canonical eligible formations can be submitted through one deterministic transactional command to create a runtime Corps with a stable `FormationId` and direct operational attachments while leaving administrative parentage unchanged.
- A dark operational shell with a compact top strip and collapsible left command dock. OOB, contextual inspection and compact actions share the dock. Narrow windows switch panes. A collapsible commander shelf follows the bottom centre of the remaining map. Terrain and raw Developer diagnostics open on demand. One client-local UI-scale boundary converts viewport and camera-projection pixels into authored Bevy UI coordinates for clipped input regions. There is deliberately no minimap.
- A 24-game-hour reachable-area display and stable route preview using authoritative 15-minute travel ticks. Validated, persistent batched route layers show connected explicit-Move waypoint plans and the current peaceful leg of a contextual advance without uploading empty meshes; an advance's ultimate geographic destination remains separately visible without presenting a guaranteed route beyond contact. The selected route is strongest and other locally commandable active legs remain subdued after deselection. Both factions are locally commandable in the provisional sandbox; a future ownership/intelligence policy can narrow visibility.
- A deterministic continuous simulation clock with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, pause/resume controls, five selectable speeds, a fixed-step real-time accumulator with a per-frame catch-up cap, and clock controls in the compact top strip.
- An offline map-generation placeholder; GIS generation and ingestion are not implemented.
- Automated tests cover deterministic coordinates and map generation, OOB and operational membership, Brigade composition, transactional Corps/HQ creation and placement, automatic/manual HQ positioning, single/double-click selection, contextual and explicit order collection, Corps-line participation/cleanup/sector weighting, indexed movement/destination-intent/combat/recovery scheduling, move-to-contact and post-combat outcomes, unified entry and territorial capture, frontline projection/deployment/retry policy, focused presentation invalidation, scaled UI hit regions, generated-mesh lifecycles, clock controls, and the map-generator command. Graphical appearance and native pointer interaction still require manual verification.

Offensive objectives support **bounded offensive execution v3**. Select a capable formation/frontline and choose `Offensive Line`. Draw and Confirm/Enter; Escape cancels the drawing. Authored objectives issue no orders until `Execute`. Execution snapshots assigned Battalions, preserves fixed lanes, and coordinates adjacent groups through existing shared combat. Cautious/Balanced/Aggressive controls change required estimated odds, Organisation, commitment and exposure tolerance. Hold/Attack/Support roles preserve frontage; supporters stay at their origins on victory. A local cohesion gate limits unsupported tendrils; each forward step returns to formation planning. Failed local contacts require Pause/Resume even after posture changes. The inspector shows posture, role counts, failed contacts and planner revision. `Pause` stops only plan-owned actions; `Resume` explicitly restarts; `Cancel Execution` returns to Planned while retaining the objective. Cancel before editing an Active/Paused plan. Accepted manual orders and Shift queues take priority. Diamond objectives stay fixed while the source migrates; dashed arrows show direction, not guaranteed routes. An unresolved source suspends execution and requires Resume after recovery. Friendly control of all objective cells marks Completed. Frontline continuation, execution history and order ownership remain authoritative; UI/sector caches are disposable.

V3 adds formation operational reserves and optional Limited exploitation. The
selected offensive toolbar offers reserve None/Auto/10/20/30 and exploitation
None/Limited. Auto withholds 30/20/10 percent for Cautious/Balanced/Aggressive;
existing valid reserves stay near their friendly frontage. Limited recognises
actual local combat success, secures unsafe shoulders, and commits nearby reserves
inside a fixed two-cell envelope beyond the original breach. It preserves failed
contact latches and ordinary shared-combat rules. Defaults are Auto and None
exploitation; reserve None together with exploitation None retains the all-forward V2 path.

Selected offensive plans now offer **Highlight All/Hold/Attack/Support/Reserve/Exploiting**
with named tooltips and temporary H/A/S/R/E badges. Click the active highlight
again to hide it. **Select Reserve Cohort** replaces ordinary local unit selection
with the current reserve-selected UnitIds, including committed and retained halted
members; **Select Uncommitted Reserves** selects only waiting Reserve-role members.
The Details button cycles the compact summary, Hold reasons, each breach and each
commitment. Highlighting and selection issue no orders or formation changes.

A pending frontline replacement keeps its last complete committed rails, sectors
and hit geometry visible, including while paused. Committed unresolved results
still display authored warning geometry. See the
[V3 stabilisation report](docs/offensive-v3-stabilisation-report.md) for regression
and performance evidence and outstanding native checks.

Offensive drawing erases loops as you retrace a path. For a defensive frontline,
a reversal or an off-boundary release keeps the last valid chain. Drag **S**
or **E** to shorten or extend it, or choose **Start** or **End** and click a
new boundary point. Use **Replace** for a fresh stroke. **Undo** and **Redo**
operate on the local draft. **Cancel** leaves the committed order intact.

For sustained offensive diagnosis, the selected offensive inspector explains
retained Hold decisions, including estimated ratio versus the posture threshold.
`F3` also shows work counters over approximately 64 ticks, frontline render
rebuild totals and the selected formation's HQ responsibility/hysteresis decision.
These observations do not run the planner or change its decisions. Cautious,
Balanced and Aggressive tuning remains unchanged.

See the [V2 stabilisation report](docs/v2-stabilisation-report.md) for measured
work reductions, corrected frontline behavior, verification and native checks.
See the [V3 implementation report](docs/offensive-v3-report.md) for operational
reserve/exploitation rules, sustained work counts, line authoring and verification.

## Workspace

- `ech_core`: authoritative, deterministic domain code with no Bevy dependency, including the current synthetic map generator and map state.
- `ech_sim`: authoritative, deterministic runtime game and unit state with no Bevy dependency; it depends only on `ech_core` and `serde`.
- `ech_app`: Bevy-based 3D presentation and platform integration; it converts authoritative map and unit state into Bevy entities.
- `ech_mapgen`: offline map-generation tooling; currently a successful placeholder command.

Dependency flow is one-way: `ech_mapgen` and `ech_sim` depend on `ech_core`; `ech_app` depends on `ech_core` and `ech_sim`. `ech_core` and `ech_sim` remain independent of Bevy and presentation crates.

See [Architecture](docs/architecture.md) for the current technical boundaries and [Prototype scope](docs/prototype-scope.md) for implemented and deferred work.

## Running Project Echelon

Install Rust 1.97.1 or newer with Cargo, then run commands from the repository root (the directory containing this README and the root `Cargo.toml`). Cargo uses the checked-in `Cargo.lock`; a first build may take several minutes while dependencies compile.

### Windows MSVC debug-symbol limits

`ech_app/build.rs` disables PDB generation for the Windows MSVC app binary by
default, so normal `cargo run -p ech_app` avoids the full Bevy link's
LNK1140/LNK1318 program-database limits. This affects symbolic debugging of the
app, not debug assertions or simulation rules. It does not change dependency
compilation settings or non-MSVC builds. No `cargo clean` is needed.

For explicit app PDB generation on a toolchain that supports this build, set
`$env:ECH_APP_PDB = "1"` before building. Remove it with
`Remove-Item Env:ECH_APP_PDB` to restore the default; Cargo tracks this setting.
Core/simulation test binaries retain their normal debugging settings.

### Windows `build-script-build.exe` access denied

If Cargo reports that it cannot link or copy a dependency's
`build_script_build-<hash>.exe` to `build-script-build.exe`, check antivirus
quarantine/history before changing Rust or directory permissions. On the tested
Windows machine, AVG's `FileSystemShield.txt` explicitly recorded `EvoGen`
detections and successful quarantine of these generated files, including
`proc-macro2`, `serde`, and `crossbeam-utils`. The same build failed outside the
agent sandbox; leaving Python's virtual environment did not resolve it.

For this confirmed AVG case, review a narrowly scoped File Shield exception for
`<checkout>\target\debug\build` in AVG's Menu > Settings > General > Exceptions.
The File/Folder exception's Advanced options can limit the affected shields.
This is an antivirus configuration decision; it is not applied by this repository.
Keep protection enabled elsewhere. See
[AVG's exception instructions](https://support.avg.com/SupportArticleView?l=en&supportType=home&urlName=avg-antivirus-scan-exclusions).

After approving the exception, retry the native command below. Cargo can recreate
the missing generated executable; start without deleting the whole target cache,
changing ACLs, or restoring unrelated quarantined files. If denial persists,
check the latest quarantine entry and the exact path before expanding an exception.

```powershell
cargo run -p ech_app --locked
```

### Launch the 3D map prototype

```bash
cargo run -p ech_app
```

This opens the Project Echelon main menu. For the unified sandbox, run
`cargo run -p ech_app -- --scenario=free-play`. For Defence of Piacenza, use
`--scenario=italy-v3-logistics`. Developer / Legacy also offers the synthetic
Original, the checked-in Northern Italy V2 map and earlier V3 scenarios. Their
direct launch aliases include `original`, `italy` and `italy-v3`.

The separately generated Northern Italy candidate uses an explicit launch flag:

```powershell
cargo run -p ech_app --locked -- --scenario=italy-candidate
```

It loads `map-generation/output/northern-italy-candidate`. The candidate adds hybrid terrain,
named settlements, unscaled 2020 population observations, and canonical shared-side
rivers. Population has no recruitment/economic effects; rivers add no new combat
or movement rules. See [candidate build instructions and validation limits](map-generation/README.md).

Both featured **Northern Italy V3** scenarios load
`map-generation/output/northern-italy-v3`. It uses a configurable **experimental**
40% town / 60% city whole-hex combined-built proxy preset. This is a deliberate
change from the candidate's 10% / 35% non-water thresholds. V2 stays unchanged.
City/lake labels and selected-place outlines describe observed geography;
urban associations are bounded approximations, not municipality boundaries.
The [V3 guide](docs/northern-italy-v3.md) explains the metric, alternatives,
cached reclassification and native Windows preview commands. If V3 is missing,
the scenario browser shows the package installation guide.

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

The optional `F3` Developer drawer reports camera pitch in Work / AI and retains
the other technical diagnostics. Pitch is clamped from 25 degrees to 75 degrees;
startup and `Home` reset use the configured maximum.

Macro overview controls:

- The top-strip view button cycles `Auto -> Macro totals -> Formations -> Tactical -> Auto`.
  Auto follows the projected size and local density of the map. Scroll over
  terrain or a counter. Panels keep the wheel for their own scrolling.
  The [zoom guide](docs/presentation-scalability-v2.md) explains all five
  levels, the threshold bands and how to read a local fraction.
- Overview suppresses ordinary counters/labels while retaining selected units,
  selected formation HQs and clickable active-battle markers. It softens the
  inset territorial-tint seams and preserves stored macro boundaries.
- Regional badges separate factions. They show local Battalion and HQ counts,
  with the leading Army or Corps where applicable. Click for the local list.
  Overlapping faces offer a choice of groups. Use the arrows to page.
- Hover for a summary or click to open the breakdown. Formation and individual-unit
  rows reuse OOB/inspector selection. A formation retains its full current
  command membership; opening a summary never issues orders or selects a local
  command subset. `Center` and `Zoom in` are explicit camera actions.
- `Terrain only` hides territorial faction tint without changing ownership,
  terrain classification, the terrain legend or boundary geometry.

Fractions include reserves and exclude HQs and off-map/removed units. Each
Battalion belongs to one displayed effective Division or appropriate independent
formation, rather than being counted again through every ancestor. Hidden
factions are omitted; unknown totals show `?`. The current visibility policy is
faction-wide, not contact-level fog of war. The overview cache refreshes on
relevant occupancy/membership/visibility changes; zooming only projects cached
summaries. Terrain-only display exposes some existing dark sea-level tiles at
the lower edge of the V2 map; terrain geometry is unchanged.

Selection controls:

- Move the pointer over the map: highlight the nearest in-bounds micro hex in gold.
- Left click an occupied hex: a normal Battalion or HQ click selects its physical stable UnitId. Ctrl-click toggles physical unit selection; an unmodified HQ double-click explicitly selects its represented formation without bulk-selecting descendants. OOB formation rows retain their separate Ctrl multi-selection, and **Battalions** selects effective combat descendants. Double-click tracking is client-local and follows stable identity through stacks and view changes.
- Friendly stacks hold four provisional stack points in stable `UnitId` order. Battalions and HQs each cost one point. A tactical face shows how many units share that hex. Click to browse a shared face, Ctrl-click rows to toggle units, or use **Select all** across pages. Double-click an HQ row to select its command.
- Left click an empty valid hex: select the hex and clear unit selection.
- Shift-left-click a same-faction unit: add or remove it without disturbing the rest of the selection. Opposing factions never coexist in one selection.
- Drag with the left button and release: select projected on-map counters inside the box. Shift-drag adds matching same-faction units. Small pointer motion remains a click.
- Move or click beyond the generated radius-10 map: reject the coordinate; clicking clears the selection.
- Press `F3` to open or close the Developer drawer. Its Work / AI, Terrain / GIS and Ownership tabs retain diagnostics; `F10` toggles Ownership.

Order of Battle controls:

- Press `O` to show or hide the OOB panel. Switch between **Hierarchy**, **Formations**, **Units** and **Independent**. Search by name or displayed ID.
- Click the disclosure area on a formation row to expand or collapse it.
- The Order of Battle follows the effective operational hierarchy. Use **Command** in the inspector and **Organise** to review reporting lines and organic parents.
- Click an independently commandable OOB formation label normally to replace the current formation selection. Ctrl-click toggles an eligible Division or independent Regiment/Brigade in the client-local formation multi-selection; selected rows receive primary/additional feedback. Physical HQ map clicks retain the unit-selection behavior above. Clicking empty map space or using the normal deselection path clears it according to the active context.
- Formation multi-selection is canonicalised deterministically: if both an ancestor and one of its administrative or current-effective operational descendants are selected, the ancestor is retained and the redundant descendant is removed. This prevents a Battalion roster from being represented twice.
- With two or more compatible independent lower formations, choose **+ New Corps** and review the proposed hierarchy before confirming. One transactional gameplay command carries sorted stable `FormationId` values, allocates a stable Corps identity and a dedicated stable Corps-HQ `UnitId`, and makes the selected formations direct operational children without changing their administrative parents or consuming any subordinate HQ/Battalion. Initial HQ placement first prefers a capacity-safe friendly traversable rear cell in the 4–8-microhex Corps band, then minimises summed distance to the selected subordinate HQs and uses coordinate order for the final tie. When no boundary/rear-band candidate exists, the same stable subordinate-centrality order supplies a friendly traversable capacity-safe fallback; only the absence of every legal cell rejects the command. A formation already reporting directly to a runtime-created Corps is rejected before identity, HQ, assignment, or card mutation.
- **Independent Commands** opens the current country's roster. Select rows directly, use Ctrl or Shift to combine selections, or use **All** and **Clear**. Open **Organise** for **Select all eligible**. **+ New Army** keeps selected Corps and organises loose formations into new Corps. Neither creation action needs an existing frontline.
- Choose **Organise** in the OOB or commander shelf to compare effective reporting lines and organic parents. Right-click an eligible destination, drag a formation to a superior, use Shift+Enter on the focused destination, or choose **Transfer to…** and select a destination. Review the change before confirming. See the [Free Play command guide](docs/northern-italy-free-play.md#command-organisation).
- Army Groups, Armies and Corps have portrait cards. Select a Corps to open its direct roster above the shelf. Use the breadcrumb buttons to move up the hierarchy, **All** for the top level and **Hide** to collapse it. Selecting a command card opens formation orders. **Draw front** starts the map tool and **View front** focuses an existing line.
- For a selected operationally capable Army, Corps, or Division, **Draw front** begins drawing when that formation has no order. **View front** focuses its committed line for inspection, editing or deletion. Deselecting that line returns to the formation commands.
- Use **Battalions** to select the effective manoeuvre units or **Participants** to select an open operation's roster. Ctrl+number saves a local group and Alt+number recalls it. Plain 1 to 5 still set game speed.
- Click a formation's `[HQ]` area to select its on-map HQ as an individual unit; this explicit unit-selection path clears the formation multi-selection. Selecting descendant combat units does not implicitly include the HQ.
- Selecting an HQ, or focusing a formation with an HQ, draws one batched dotted command overlay. For a Corps this runs from its own `XXX` HQ to the physical HQs of its direct effective operational Divisions, Brigades, and independently commandable Regiments; other formations retain the reporting-Battalion view. Endpoint movement uses focused stable-`UnitId` position invalidation, so unrelated units and clock-only changes rebuild neither roster nor geometry. The lines and their managed mesh are presentation-only.
- OOB, inspector, toolbar, stack-tray, battle-detail, and clock clicks are consumed by the UI and do not select or order the map beneath them. Native buttons and manual hit regions share the same responsive UI coordinate conversion as their rendered content.

Movement orders:

- Right-click friendly ground to march, or hostile ground to advance and attack. Repeat to redirect. Shift-right-click queues another leg. A direct order never creates a front. **Resume plan** releases selected manual orders and holds.
- Drag from open ground for a rectangle. Ctrl-click toggles a unit and Ctrl-double-click adds a command. Use **Parent** to promote the selection through effective reporting lines. Choose **Relocate → Plan formation march** for an explicit plan with facing or tactical advance options.
- `Move` and `Attack` remain alternate explicit workflows. Choose `Move` for movement/reachability preview and move-only right-click orders, or `Attack` for attack preview, typed eligibility feedback, and attack-only right-click orders. `Move` shows informational reachability-band outlines at 12 hours (cyan) and 24 hours (amber); these bands do not limit orders.
- In `Move` mode, hover a reachable coordinate to preview a raised deterministic arrow route and display its travel ticks plus formatted game hours/minutes.
- In `Move` mode, hover an occupied, invalid, or unreachable coordinate to receive an unavailable indication instead of a false route.
- In `Move` mode, right-click any reachable valid empty coordinate on the loaded map to replace the remaining plan; Shift-right-click appends another waypoint without a 24-hour distance cap. Later legs are calculated only when needed.
- A contextual advance shows its current peaceful route plus a separate ultimate-destination marker/readout; no line beyond contact is stored or presented as a guaranteed route. Explicit Move retains the complete connected waypoint-chain display: the stored active leg is authoritative, while later display legs are cached advisory paths. Other locally controlled active work retains subdued active-leg arrows after deselection. Both sides are locally controlled in this sandbox; multiplayer ownership and intelligence filtering remain deferred.
- Contextual orders submit a stable unit snapshot to `PlayerOrder`. The simulation assigns legal positions near the point and reports partial success per unit. Rejected members retain their previous orders. HQs only move to friendly positions. **Battalions** selects just the effective combat descendants.
- Unit commands use one exclusive client-local map tool. `None` owns contextual advance-to collection without a preview; `Move` owns only movement preview and move-only single/group right-click; `Attack` owns only attack preview and attack-only right-click; Front Line Draw/Edit owns neither ordinary order flow. Selecting another map unit clears an explicit tool, including Shift-additive selection. Invalid explicit attacks show the shared authoritative rejection reason and queue no empty command. Eligible selected Infantry Battalions create or join the target's existing combat; HQs are rejected. Six active attackers, four active defenders, and four active attackers per direction are provisional limits, with excess eligible units held in deterministic reserve. Explicit Attack remains a compatible adjacent-only control path through the same attack eligibility, combat creation/joining, resolution, cleanup, and advance implementation used by destination contact. Active-combat arrows and already-issued routes remain status presentation in every tool.
- Destination planning reads current occupancy and territorial state rather than retaining future defender IDs. It commits only the peaceful route prefix before the first currently hostile-occupied coordinate. Hostile-controlled but empty terrain remains ordinary legal movement for an organised combat unit and is captured through the shared entry boundary; hostile occupancy, not control tint, creates contact. If the occupant leaves before contact submission, the intent replans instead of attacking stale state.
- At live contact the current movement leg is cleared, the existing attack command is submitted once, and the intent waits on that `CombatId` without repeated route searches or attack submissions. An attacker victory reactivates the current destination from the unit's actual coordinate; reaching it consumes that queue entry and activates the next appended geographic destination. Rejection, attacker failure, combat cancellation, routing, defeat, or a permanently invalid or unrouteable continuation ends the whole intent with a typed terminal reason: cancellation/failure clears every remaining queued destination, while the terminal record remains queryable as history. A temporary friendly stack-capacity block on the current executable leg instead retains the existing movement plan's wait/retry behavior without repathing or submitting contact.
- Contextual HQ orders, automatic HQ positioning, and defensive frontline deployment retain their existing friendly-only `MovementPlan` paths. They never create `DestinationIntent`, initiate contact, or automate an attack.
- Regiment/Brigade, Division, and Corps HQs use the ordinary authoritative movement-plan and fixed-tick execution machinery. When an HQ's formation owns a frontline, or directly participates in a Corps line, its relevant effective line/derived sector schedules a rear-position check. Desired/acceptable inclusive distance bands are Regiment/Brigade `1–2`/`1–3`, Division `2–4`/`1–6`, and Corps `4–8`/`2–12` microhexes. A valid cell must be friendly controlled, traversable, capacity-safe, closer to the friendly edge than its opposing mate, and reachable through friendly territory. Integer ranking uses desired-band penalty, summed distance to the responsibility's friendly-edge coordinates, then stable coordinate order; the chosen target becomes a normal movement plan rather than a teleport.
- Acceptable bands provide hysteresis: an HQ already at, or already moving toward, any still-acceptable rear cell keeps that position/plan even when another cell scores slightly better. A successful direct replacement, append, or group-area player order records the assigned HQ destination as a formation-specific preference and tries it before automatically ranked cells while it remains friendly-reachable and inside the acceptable rear area; neutral/hostile, invalid, unreachable, wrong-side, too-near, or too-distant preferences are discarded. Frontline geometry/participation/operational responsibility changes enqueue only relevant HQ checks; effective projection is compared before scheduling, so a settled front, an unchanged distant reprojection, and an unrelated Battalion move cause no repeated HQ rescoring or route search.
- Each active engagement has one terrain-anchored `A#/D#` battle marker. Clicking it opens the opaque client-local battle inspector with close and pin controls. Results are pinned by default. Unpinned completed results remain for three real seconds; pinned results remain until closed. Marker and panel input is consumed before ordinary map commands, while Front Line Draw/Edit owns its pointer and deliberately ignores combat markers.
- Stack, selection, formation, and combat-group inspectors derive integer personnel and maximum-Strength-weighted Organisation readiness. HQs and defeated units do not contribute, routed units remain explicit, equipment is unavailable, and effective readiness currently equals personnel readiness.
- Low-opacity blue/red batched overlays derive from authoritative control without replacing terrain materials. A separate thin line uses the authoritative canonical shared-edge query and remains visible even without an order. Committed frontlines render their effective current-boundary chain as a thick faction-backed rail with repeated friendly-facing teeth, remain offset toward the owning side, and are hit-tested through that effective geometry. Hovering one shows the authored owner and echelon; a Corps sector also shows its responsible direct operational subordinate and current operational command chain. The tooltip is calculated from effective geometry and derived sector allocation only and never changes simulation state. `FrontLineCoverageLevel` reports organised combat Battalions currently associated with the order per distinct frontage microhex: blue for at least two, green for at least one, yellow for at least three quarters, orange for at least half, and red below half. The numerator is roster readiness, not immediate deployability: an organised engaged or manually overridden member, or one without a current target, still counts. Colours never limit drawing or override stack capacity.
- Select a command with an HQ or command host. **Draw front** opens a local draft. **View front** focuses an existing line. **Edit front** starts on the current committed primary when available and falls back to the reference. Use **Replace** to redraw. **Enter** or **Confirm** rechecks the boundary before submission. **Escape** or **Cancel** discards local changes. Edit delegated Corps geometry through the Army master. If an edit would lose responsibility or worsen a critical gap, the original line remains in force.
- The confirmed chain is authored reference intent; the operational rail and its hit testing normally follow the separately derived effective current boundary. The last valid effective chain and exact contact-replacement lineage are authoritative continuation history, separate from authored intent. The four-microhex local limit compares the previous source with all descendants after a split, permitting accumulated advance without measuring only the surviving main child against a large former salient. Legacy/cold projection retains its authored endpoint and length limits. If neither projection nor proven open continuation is safe, no unrelated boundary or historical display substitutes for authority: deployment-derived state is released and the complete authored chain is rendered and hit-tested as a warning rail with the typed unresolved reason, retaining Edit/Delete access. A later relevant control change can resolve the authored order again without redraw. Focused invalidation follows the current seed plus the authored recovery corridor; distant control changes, occupancy, and ordinary unit movement do not reproject it.
- When a create or explicit edit command is applied, it immediately reconciles deployment and queues ordinary movement constrained to friendly control. A newly created Corps line snapshots all then-eligible direct operational Division, Brigade, and independently commandable Regiment formations into a sorted stable-`FormationId` participation set. Participation is separate from operational attachment: attaching another eligible formation later does not silently add it to an existing line. The one authored Corps chain is partitioned only among explicit participants. Integer largest-remainder shares use represented effective manoeuvre-Battalion counts, then stable operational order and `FormationId` for ties; the resulting ranges are contiguous, non-overlapping, preserve line order, and cover every usable slot exactly. Represented strength means combat-capable, positive-Strength, non-defeated Battalion leaves and deliberately ignores Organisation and Active/Routed state. A participant receiving no slot has a zero-length reserve sector; a non-empty frontage with no represented strength is typed unavailable. Each participant's currently deployable Battalions deploy only inside its sector. Later control changes reproject effective geometry immediately, while assignment stretch/rebalance occurs at the next deterministic tick boundary. An unresolved line retains editable intent but releases its roster, assignments, claims, and owned movement.
- Defeated, out-of-roster, and invalid-owner cases remain unavailable until order or membership state changes. `NoCapacity`, temporary `NoRoute`, engagement, routing, and direct/group movement overrides are transient: focused occupancy, reservation, combat, readiness, membership, geometry, and control invalidations retry only affected lines at a deterministic tick boundary. An idle settled line is not retried every tick.
- While a Corps-owned frontline is selected, select an eligible direct subordinate Division, Brigade, or independent-Regiment HQ. The frontline context remains active and the toolbar shows `Remove from Front` when assigned or `Assign to Front` when unassigned. That reliable button and the optional Ctrl-click HQ shortcut both queue the same authoritative `SetFrontLineParticipation` command. Repeated Ctrl-clicks over a same-hex HQ stack cycle eligible HQs in stable `UnitId` order and wrap; outside a Corps-line context, Ctrl-click remains ordinary formation multi-selection. Removing participation does not detach or reparent the formation: it receives no sector or weight, its Battalions release that Corps line's claims/routes without being automatically moved elsewhere, its own authored line remains intact, and its HQ remains a dotted-line Corps subordinate. Re-adding it triggers deterministic repartitioning; if it later leaves the Corps operational hierarchy, validation removes its stale participation and releases the same derived state.
- Separate authored formation-owned orders may overlap the same physical sector; they are not merged or jointly owned. Creating or attaching a Corps never silently deletes a subordinate's existing order. Each Battalion has at most one responsible order, with the deeper current effective formation taking precedence and the lower stable frontline order ID breaking equal-depth ties. A Corps line's participation/derived sectors are internal deployment responsibility under that one Corps order, not operational attachment or joint authorship. Frontlines never automate attacks.
- An ordinary single click on an on-map HQ selects its physical `UnitId`; an unmodified double-click explicitly selects the represented formation. Use `Select combat units` for effective operational combat descendants without the HQ. Right-click after physical HQ selection uses the HQ movement path; right-click after explicit combat-unit selection orders those selected descendants. Every toolbar click prints a development diagnostic to the terminal, including the selected inspector unit and formation for Front Line activation.
- Press `H` to clear the remaining movement plan and any active destination intent without changing the unit's authoritative hex.
- The client keeps active formation, selected physical HQ/unit, and selected frontline context as separate local concepts. The contextual toolbar shows optional explicit Move, Attack, and Halt actions for unit selection; Select combat units, Create Corps when eligible, and the create-or-focus Front Line action for formation selection; Edit/Delete/Deselect plus context-sensitive Assign/Remove for a committed Corps frontline; and Confirm/Cancel while drawing or editing. Clicking a Corps-owned line focuses its owning Corps, clears generic unit selection instead of bulk-populating descendant `UnitId`s, retains the line for edit/delete/assignment, and exposes compact assigned/unassigned and derived-sector responsibility. Selecting an eligible subordinate HQ changes the participation subject without discarding that line context; Deselect explicitly exits it. Delayed button tooltips describe enabled actions and typed disabled reasons, and hidden toolbar nodes do not capture map input.
- Left click retains the existing hex/unit-selection behavior and does not itself issue an order.

Simulation clock:

- The application starts paused at `1 January 1935, 00:00` with Speed 1 selected.
- The top strip shows the current date, 24-hour time, paused/running state, and selected speed level, plus clickable `[-] [Pause/Resume] [+]` and `1 2 3 4 5` controls.
- `Space`: pause or resume. `Minus`: decrease selected speed. `Plus`/`Equals`: increase selected speed. `1` through `5`: select Speed 1 through Speed 5.
- The provisional speeds advance `1, 4, 12, 32, and 96` authoritative ticks per real second; with a 15-minute tick this is `15 minutes, 1 hour, 3 hours, 8 hours, and 24 hours` of in-game time per real second.
- Changing speed while paused does not resume time. Speed does not wrap below Speed 1 or above Speed 5.
- Authoritative time advances only in whole 15-minute ticks; frame delta is never passed into the simulation. A per-frame cap limits catch-up after a stall, and retained excess time is preserved for later frames (clamped only to prevent a permanent spiral).
- Each authoritative tick advances the clock, refreshes operational-boundary state, reconciles pending frontlines, processes focused HQ work, then processes the ordered active-movement, active-destination-intent, and due-combat indexes. When combat state changes, destination intents are revisited so completed contacts can terminate or freshly replan from their actual post-combat state before recovery eligibility and due Organisation-recovery candidates are processed. Every fourth tick, reserves are validated/promoted, combat applies simultaneous deterministic integer loss budgets, and eligible stationary units recover Organisation. Two, three, and four-or-more active axes add provisional 10%, 20%, and 30% integer attack pressure. Routed defenders retreat only to friendly-controlled legal hexes and never capture; if none exists they are marked `Defeated`. That terminal no-retreat result removes the counter from occupancy/on-map presentation but retains the authoritative `Unit`, stable OOB relationship, and final coordinate for history. It is not a surrender or encirclement system, neither of which is modelled. Organised advance-eligible attackers enter the vacated target through the same capture boundary used by movement, ranked by primary axis, Organisation, Strength, then stable ID, never exceeding stack capacity. Combat finalisation clears target, active-ID, and every participant engagement index while retaining history.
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

Also run `rustfmt --edition 2024 --check` directly on Rust files loaded with
`include!`, which Cargo formatting does not discover. Focused overview checks:

```bash
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
```

For native close/overview/close screenshots and unchanged-state assertions:

```powershell
$env:ECH_OVERVIEW_CAPTURE = '1'
cargo run -p ech_app -- --scenario=italy
Remove-Item Env:ECH_OVERVIEW_CAPTURE
```

This writes renderer captures to `artifacts/zoom-macro-overview-v1/` and exits
after verifying transitions, stable counts and an empty command queue. It does
not regenerate the map. See the [verification report](docs/zoom-macro-unit-overview-v1.md)
for the recorded 1,074-test workspace pass, native captures and an alternate
output build when Windows locks an already running app executable.

### Test the pure-Rust simulation layer

```bash
cargo test -p ech_sim
```

This tests stable unit and formation identity, OOB validation and effective operational traversal, transactional Corps creation, manoeuvre-strength queries and proportional subordinate-sector partitioning, occupancy and authoritative entry, indexed movement/destination-intent/combat/recovery scheduling, territorial control, frontline projection/deployment/retry behavior, movement-to-contact and continuation outcomes, route outcomes, and deterministic tie-breaking without launching Bevy.

## First playable battle interface

The native battle interface uses opaque panels and retained local battle IDs. Click a battle marker to inspect attackers and defenders, drag the title bar, and use rows to select actual battalions or their formations for existing command controls. Results are pinned by default; closing a panel changes no order. Unpinning restores the existing three-second ended-result retention. Wheel-scroll participant pages, stack lists, the OOB or the selection inspector. Tab/Shift+Tab focuses visible enabled buttons; Enter/Space activates, and Escape leaves keyboard focus before map shortcuts apply.

For a repeatable real contact on the unchanged standard map, in PowerShell:

```powershell
$env:ECH_BATTLE_DEMO = '1'
cargo run -p ech_app
```

This stages four existing attackers and two defenders using ordinary movement and attack commands, then opens the paused battle. Space resumes actual resolution. Remove the variable with `Remove-Item Env:ECH_BATTLE_DEMO` to return to ordinary startup. The formation-objective validation, controls, limitations and native measurement instructions are in [the command-loop guide](docs/first-playable-command-loop.md) and [the interface report](docs/first-playable-battle-v1.md).

## Deliberately not implemented

The prototype supports named saves, encounter victory and defeat, and temporary battle groups. The scenario catalogue identifies which games enable river crossings, supply or personnel. General strategic AI, a linked campaign, economics, diplomacy, air and naval systems, multiplayer, and world-map ingestion remain outside the current slice. For formation and command limits, see the [prototype scope](docs/prototype-scope.md) and individual system guides above.

The standard starting OOB has five independent roots per side: three Infantry Divisions, one Brigade and one Regiment. Players create all higher-command groupings through Create Corps or Form Army; there is no Force formation or Force HQ at startup. Army still requires Corps. See [independent startup correction](docs/independent-startup.md).

Army and Corps HQs display `XXXX` and `XXX` respectively. Selecting an Army or its Corps shows authoritative sector responsibility through a cached presentation overlay; Coverage distinguishes delegation defects from local coverage deficits. `Reconsider sectors` requests one bounded authoritative boundary adjustment when a deficient Corps has a sibling with safe surplus. See [V1.3 command presentation and frontage stabilisation](docs/command-presentation-frontage-v1.3.md).
