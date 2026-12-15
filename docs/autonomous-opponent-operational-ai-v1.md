# Project Echelon · Autonomous Opponent and Operational Command V1

This records V1 behaviour. See [Operational AI V2](operational-ai-v2-dynamic-frontlines.md)
for current Army delegation, defence and follow-up decisions.

## Start a game

Choose **Scenarios → Northern Italy → Free Play**. Choose **Country A**
or **Country B**, then **Human vs AI** and **Start Game**. The game
opens paused. Press **Resume**. The other country starts to organise
on the first fixed tick. This mode has no victory timer. **Human vs
human · Manual sandbox** keeps the familiar local side switch and is
the default. Both players use the same machine.

[Free Play setup with Country B selected](images/autonomous-opponent-operational-ai-v1/free-play-menu.png)

The **AI** button on the top strip gives the opposing side, phase and
next review tick. Open it to compare the last command and decision
with the current Army and Corps situation. A battle can start between
reviews. The objective section always describes the live operation.
**F3 → Work / AI** lists up to 24 decision transitions, newest first.

To take over, pause the clock, open **Country** and choose **Take over**
for the opposing side. This ends national AI control for the session.
The old country's queued client input, selections, tool and draft are
cleared. Already admitted orders continue, including pauses. The other
side receives no replacement country controller. You can then switch
countries as in the manual sandbox. Load an earlier AI save or start a
new game to play against the computer again.

### Who can issue orders

The host binds controller and country separately from the submitted
command. The country, faction and legacy command paths check ownership
before mutation, including mixed batches and nested operation targets.
The national planner can submit only for its live grant. A takeover
removes that grant and its scheduled work together.

Local commands keep their existing modes. **Manual** is the default,
**Assisted** requires approval, and **Delegated** checks the permissions
of the exact formation. Giving an Army authority does not grant it to
the Corps. A manual pause, cancellation, changed membership or edit
can invalidate an outstanding proposal. The AI uses national authority
for its decisions and leaves every formation's commander policy alone.

## Commander shelf V3.1

Select an Army to open its Corps on the right. **Hide Corps** and **Show Corps**
change the horizontal strip without changing the active command. Select a
Corps to inspect its own duties and highlight its forces. The upward tray
shows its direct reports. **All** returns to the roots. Use **Independent** for
unattached commands. Right-click or drop on the actual card to review a
transfer. The parent name above the cards is a navigation link.

The active Army stays on child pages when two cards fit. At one card the
parent name remains beside the toggle. In the shortest layout the tray
identifies both parent and child. Close it to page through the shelf.
Existing Army Groups use **Show Armies**. Selection, expansion and paging
live in the client and reset on session or country change.

| Selecting a Corps at 1920 × 1080 | Selecting the sibling |
| --- | --- |
| [V3 starting point](images/autonomous-opponent-operational-ai-v1/shelf-before.png) · [V3.1 Corps 1](images/autonomous-opponent-operational-ai-v1/shelf-first.png) | [V3.1 Corps 2](images/autonomous-opponent-operational-ai-v1/shelf-second.png) · [Compact reports at 2×](images/autonomous-opponent-operational-ai-v1/shelf-compact.png) |

## Why the Army stopped short of Milan

The reproduction uses the description of the player session. No original
save or screenshots accompanied the objective. In Northern Italy Free Play
as Country A, leave the third Division independent. Form an Army from the
other four commands. Draw the 16 connected northeast/east edges at q = 0,
r = −6 through 1. Draw four objective cells at q = 10, r = −6 through −3.
The last cell is Milan, V3 global cell 9654050. Choose Aggressive and 10%
reserve. Execute. At tick 4 pause the operation and resume it before advancing
the clock. Country B receives no orders in this experiment.

| Observation | What it means |
| --- | --- |
| [Planned](images/autonomous-opponent-operational-ai-v1/milan-planned.png) | Drawing sets intent. Execute admits the current roster. A frontline assignment alone does not start the attack. |
| [Approach](images/autonomous-opponent-operational-ai-v1/milan-approach.png) | Army 20049 delegates to Corps 20050 and 20051 on sources 2 and 3. Their snapshots contain 13 and 12 distinct Battalions. The Army itself owns none. V3 displayed the empty parent roster on some surfaces. |
| First territorial change at tick 25 | Reconciliation publishes changed geometry at 26. Pending geometry cannot authorise another contact. |
| [Contact at tick 49](images/autonomous-opponent-operational-ai-v1/milan-battle.png) | The defenders at (3, −2) retreat. Battalions 1002, 1009 and 1012 advance. Two more contacts open at ticks 92 and 95. |
| [Split at tick 102](images/autonomous-opponent-operational-ai-v1/milan-split.png) | After the tick 101 change, Army generation 14 has open primary 1 with 25 edges and closed component 2 with 10. The master order stays active. Both Corps lose a supported scope and suspend with `SourceUnresolved(NoConnectedBoundaryPath)`. Their two attacks end with `AttackersCancelled`. |
| Tick 384 | Zero of four objective cells held. All 25 admitted Battalions ready, 3,000 of 3,000 stock, no failed contact latch. The original run recorded 159 participant position changes, 13 control-changing ticks and 12 changes to the pair of Corps generations. These counts measure different events. |

Ordinary Army delegation requires one open committed component. A closed
pocket has its own identity and cannot inherit offensive authority. Check
**Plan settings** and the two Corps rows before reactivating. For this split,
pause the Army order, resolve the pocket through valid orders and check that
one continuous line with both Corps scopes is restored before resuming.
Repeated Execute cannot repair a missing scope. If the objective needs to
change, use the normal plan controls to author new intent.

### Reading progress

**Inspect → Operations**, **Plan settings** and the toolbar use effective child
plans, including explicit overrides. Removed rows are history. A designated
reserve, a waiting Battalion and a commitment to exploit a breach describe
different facts. Distances count hexes to outstanding assigned objectives.
They do not predict route duration. The detailed view also covers access,
route and capacity blockers, protection, local opposition, primary and
secondary identity, recovery, failed contacts and depth limits.

The inspector reads existing evidence. A separate display sampler visits up
to 16 active lanes every eight simulation ticks. It compares the committed
generation, held objectives, participant positions and travel progress.
Seven equal samples span 48 ticks (12 game hours). Combat, genuine
reorganisation, changes and gaps in observation interrupt the sequence.
Plans with more than 128 participants or objective cells skip this history.
The display window starts cold after load. It never feeds a commander.

### Execution repairs

A held Corps released by its Army used to start its own plan even while
the parent was still planning. Commitment now starts a deferred child
only under an active delegation. Failed child admission rejects both
changes. A release during planning or pause leaves launch to Execute or
Resume. A second problem affected stationary reserves and recovering
participants. Their previous hold had never searched for a route. The
local planner now reuses only an actual positive or negative approach
result with unchanged inputs. It can reconsider one newly eligible
Battalion while reusing its neighbours' decisions.

Counterattack selection now checks the combined effect of adjacent
eligible donors on physical holders, local support and coverage power.
Two individually replaceable guards cannot both leave their stack if
that would expose the shoulder. Among equally severe threats with equal
continuity and recent losses, a local power deficit breaks the tie before
coordinates. Hold, fallback permission and the ordinary odds test still
apply.

## How the opponent decides

The optional V1 country controller in `ech_sim/src/state/opponent` owns a
single national grant. Its unit of work is one review on the simulation
clock, with at most one submitted command. It retains no queue of future
orders. The operational, defensive, movement, combat and logistics systems
continue to own execution. Production stays at the country's existing
allocation. The opponent never converts personnel or grants itself stock.

1. Check up to 16 indexed independent commands. Use at most five eligible
   roots and preserve existing Corps through ordinary Army creation.
   A root with no current superior can still help create one. If five
   qualify, transfer the smallest eligible non-Corps formation to the
   weaker accepting Corps and designate it as that Corps' reserve.
2. Find a connected five-position defensive line on the actual central
   boundary. Search 13 columns and nine row centres. Use terrain, control
   and nearby friendly concentration, then validate all ten edges.
   The Army delegates its actual line. Allow 16 ticks for deployment.
3. Sample three connected objectives two to four columns beyond the
   median leading position of the current open primary. Require the
   original rows and at most five steps per row. Prefer avoiding stacked
   opposition, contact over empty ground, then a three-step advance,
   lower total resistance and stable coordinates. Normal plan admission
   partitions the cells among the Corps. Set Aggressive and 10% reserve
   and require at least half the Army's power ready to launch.
4. Review progress every eight ticks. Check loss of reference or rear
   ground, local defensive combat and stacked enemy power above 3:2.
   Reuse commander intelligence's reserve eligibility and operation safety
   checks. A threat or blocker can release the designated formation once.
   The Corps still decide who can move, fight, exploit or hold.
5. Track held cells, distance and generation. Movement, combat, recovery
   and pending projection interrupt the 48-tick inactivity window.
   Containment normally waits 32 ticks. A different committed generation
   on this Army's line can bring a review forward at eight-tick intervals.
   A failed contact, exhausted
   depth or split line cannot authorise a fresh plan. A completed and
   held objective permits a 32-tick regroup, another check of control,
   readiness and stock, then an explicit edit followed by a new Execute.
   Try at most three candidate ranks. Rejected structural commands enter
   Hold. Hold retains the current duties and reports the outcome.

Local reorganisation continues under the posture's power thresholds.
Below one third ready or 30% stock, the country can pause a safe active
operation with no breach. It retains the parent and child revisions.
Resume requires that exact owned pause, a fresh command safety check,
48 elapsed ticks, at least two thirds ready and at least half stock.
In particular, Resume clears contact failures in the ordinary command
path. The controller refuses that path if a failed contact is present.

### Observation boundary

V3 exposes terrain and territorial control. There is no fog-of-war model.
The observation adapter uses the existing faction-aware estimator's
local defender count and power. These are exact for active defenders in
a battle or for eligible, organised, unengaged defenders up to the
active slot limit. Other occupants need not count. It samples at most 120 approach
cells per objective review, 48 reference edges and 48 primary edges per
threat review. By convention the adapter reads no foreign command plans,
order queues, strength elsewhere or stockpiles. Its input is still a
reference to the game state. Own-side facts use current participant
snapshots and actual stock. Disposable supply connectivity, display history,
camera state and interface refreshes have no role in decisions.

### Scheduling, ownership and saves

The host calls the national controller after handoffs, command summaries
and formation intelligence. It advances one setup step per due tick and
consults the current line and plan again before acting. During Hold it
records an observation every 96 ticks. A change between reviews can take
time to appear in a decision. No strategy runs on a paused clock.

The V11 save envelope carries the V1 policy version, national grant,
formation and source IDs, objective, phase, attempts, last and next review,
recovery deadline, owned pause revisions, progress markers, commitment
flag, latest command and recent transitions. Reload continues the same
schedule. A malformed grant or stale pause cannot authorise a resume.
Manual Free Play and a session saved after takeover use V10. Earlier
formats do not acquire a national controller on load.

### Limits of V1

The opponent is designed for the Free Play starting deployment. It works
one central Army frontage and its delegated Corps. It does not search
the whole theatre for a second front, rebuild a split Army line or
guarantee continuous pressure. Pending transfers and changes to actual
membership can remove authority. Recruitment, factory changes, manual
reactivation of failed contacts and automatic withdrawal beyond the
existing rules are outside this policy. Independent units and temporary
loans retain their real command relationships. There is no network layer.

## Windows launch

Use a fresh PowerShell window, Rust 1.97.1 or newer and a
[validated V3 installation](northern-italy-v3-package.md).
These paths isolate build files, saves, preferences and test output.

```powershell
Set-Location E:\Project-Echelon
$root='E:/Project-Echelon/target/opponent-play'
$env:CARGO_TARGET_DIR="$root/build"
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
New-Item -ItemType Directory -Force -Path $root,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
cargo build --locked -p ech_app
cargo run --locked -p ech_app
```

For direct launch with the same paths, close the game between commands.
The first starts as A, the next as B, and the last restores manual play.

```powershell
$env:ECH_FREE_PLAY_OPPONENT='1'
cargo run --locked -p ech_app -- --scenario=free-play
cargo run --locked -p ech_app -- --scenario=free-play --faction=b
Remove-Item Env:ECH_FREE_PLAY_OPPONENT
cargo run --locked -p ech_app -- --scenario=free-play
```

[Native screenshots, replay digests, test commands and benchmark results](autonomous-opponent-operational-ai-v1-verification.md)
