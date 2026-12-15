# Northern Italy — Free Play

Free Play starts paused. Choose Country A or Country B in the theatre browser.
The default **Human vs human** sandbox lets you switch sides in **Country**.
Choose **Human vs AI** for an opponent that organises, defends and attacks
once the clock runs. Open **AI** to follow its decisions. Pause and select
**Country → Take over** to end computer control permanently in this session.
Both modes have no deadline. For a timed encounter choose Defence of Piacenza.
[Opponent controls, operational progress and paused examples](operational-ai-v2-player-checklist.md)

Direct launch uses `cargo run -p ech_app -- --scenario=free-play`. Append
`--faction=b` to start as Country B. Set `$env:ECH_FREE_PLAY_OPPONENT='1'`
before a direct launch to enable the opponent for a new game. A loaded save
keeps its own control mode. The selected country appears in the HUD
and its formations open in the Order of Battle. The browser's **Scenario
details** control shows the map, rules and saved scenario ID.
[V3 installation and source credits](northern-italy-v3-package.md)

To review a formation's orders, select it and choose **Inspect → Commander
intelligence**. **Manual** is the default. A country switch changes which
policies you can edit. Existing commanders continue under their original
country and permissions. See the [opt-in command demonstration](operational-command-intelligence-v1.md)
to try Assisted approvals and Delegated execution.

## Starting forces

The [command room](operational-command-room-v2.md) counters follow the country selected in the Country panel.
Hover or keyboard-focus Manpower to see raw manpower and each trained reserve.
Deployed shows actual staffing, establishment and vacancies. The Supply counter
shows national stock and the trailing production and delivery totals. Both factory
counters open the country panel. Military shows assigned factories over capacity.

Each country fields three independent Infantry Divisions of nine battalions, one independent four-battalion Brigade and one independent three-battalion Regiment. Each of these five formations has one physical HQ. The 34 battalions and five HQs per side use the existing Northern Italy deployment, territorial split and administrative roster. Both sides start fully staffed. Named officers occupy existing officer slots.

## Command organisation

Open **Independent** on the shelf or click the **Independent Commands** alert.
The roster includes all commands without an effective superior. The alert
counts open decisions. Choose **Organise** to see **Assign / keep** and **Keep
independent**. Acknowledged commands remain visible in the hierarchy and roster.

For a single Battalion, select its **II** row. In **Overview** check **Reports
to**, then choose **Detach to independence** and confirm the review.
**Return to organic command** restores its reporting line. **No current duty**
concerns operations only. See the [screenshots and shortcuts](command-interface-oob-v3.md).

1. Click the body of a row to select it, Ctrl-click to toggle or Shift-click to
   select a range. The roster has **All** and **Clear**. Double-click a row to
   centre the map. **Organise** opens the manager for **Select all eligible**,
   **Inspect** and **Locate**.
2. For an Army first, choose **+ New Army** on the shelf. Existing Corps keep their HQs and
   children. The review lists which loose commands will report to each new
   Corps. For a Corps first, select at least two eligible lower commands and
   choose **+ New Corps**. Operate it independently, combine it with other
   commands later or attach it to an existing Army.
3. Review proposed names, HQs, staffing and current reserves. **Confirm**
   queues one command. **Cancel** discards it. An HQ starts vacant and draws
   personnel through the replacement system. Named officers take their posts
   as staffing permits. An assignment warning about missing superiors can
   coexist with available creation actions.
4. Select the commander card on the bottom shelf. **XXXX** denotes an Army
   and **XXX** a Corps. Army selection shows the Corps alongside it. Select a
   Corps to see a vertical roster of direct subordinates. Use the
   breadcrumb buttons or **All** to return. **STR** and **ORG** show aggregate
   current versus maximum battalion values. **!P** indicates personnel
   vacancies. **!S** flags stock below capacity in the command's own HQ or
   its effective battalions.

**New Army** and **New Corps** open the same review for a valid selection.
If the selection is incompatible, the organisation panel explains why.
Only a confirmed creation can allocate HQs.

### Change operational reporting lines

For a quick reinforcement, select the independent formation and right-click
the Army card. Choose an eligible Corps or right-click a Corps directly.
**Confirm** changes the reporting line. Inspect the reinforcement to see
whether it has a frontage assignment. **Join frontline** is a separate
decision and leaves active plan rosters intact. **Join operation** in
**Organise** admits an eligible formation to existing defence and attack
rosters. **Remove from operation** leaves it under its current superior.
See the [handoff checklist](live-command-handoff-v1.md#manual-checklist).

For detailed transfers, choose **Organise** in the roster, OOB or shelf.
Use **Show hierarchy** in the manager if the tree is collapsed.
Expand with **+** or search by name. The operational parent gives orders.
The organic parent remains unchanged by a transfer.

Drag one command or a compatible selection onto a superior. Green destinations
accept the selection. Hover over a blocked destination to read its reason.
Drop onto **Independent** or choose **Detach to independence**.
A Corps raised inside an Army can operate alone, switch Armies or **Return
to organic command**. Select a single Battalion to attach it to a Regiment
or Corps. An existing temporary loan must first be released or expire.

For the same workflow with buttons, select the commands, choose **Transfer to…**
and pick a destination. Tab and Shift+Tab traverse visible buttons. Enter or
Space activates one. Page Up and Page Down scroll the panel. Escape cancels
the current gesture or review. The simulation checks the entire group again
on admission. A pending request keeps current orders in force. Inspect it
in **Organise**, wait for the stated condition to clear or use **Cancel
pending handoff**. Choose **Release reserve** to release a designated reserve.

### Give orders

Choose **Draw front** on the selected command. Trace connected friendly
boundary edges and confirm. **View front** returns to the existing front. Use its
contextual controls for defence, fallback, an offensive line or a supported
**Hold** or **Capture and Hold** objective. The Army delegates its frontage to
Corps. Select a Corps to see its sector and use the existing Coverage display
to investigate gaps. Formation selection alone issues no movement orders.

## Starting resources

Both countries use the same provisional endowment so you can compare the same rules from either side. The trained pool covers three full battalion establishments, with another 4,000 raw personnel available for manual conversion. Each country's 30,850 deployed people are counted separately.

| Opening national balance | Per country |
| --- | ---: |
| Raw manpower | 4,000 |
| Trained regulars | 2,400 |
| Trained NCOs | 240 |
| Trained officers | 60 |
| National supply points | 32,000 |
| Civilian factories | 6 |
| Military factories | 4 |

Automatic personnel conversion starts off. Civilian capacity stays idle. All four military factories initially make national supply. Click **Supply** and scroll to **Supply & industry** to use **Remove 1** or **Assign 1**. See [production and alerts](free-play-sustainability-v1.md). Replacements spend the country's typed personnel, and each supply delivery spends its national stockpile. Edit these balances in the [Free Play country setup](../assets/scenarios/italy-free-play-v1.json). It binds Country A to side A and depot 1, and Country B to side B and depot 2. A rebuild picks up changes. Saves bind the country templates, opening setup bytes, supply policy and V3 environment.

## Supply endurance in game time

Each side has a depot with throughput of 288 supply points per hour and a weighted range of 40. The game checks supply every four 15-minute ticks. An idle, moving or engaged battalion requests 2, 4 or 8 points per hour respectively. An idle HQ uses 1 and an active HQ uses 2. Each physical unit consumes according to its own activity.

| Activity sustained by one side | Points/hour | Points/day | Net per day with four factories | Days at that net draw |
| --- | ---: | ---: | ---: | ---: |
| 34 idle battalions, 5 idle HQs | 73 | 1,752 | +648 | Growing |
| 34 moving battalions, 5 active HQs | 146 | 3,504 | -1,104 | 28.99 |
| 10 idle, 12 moving, 12 engaged battalions, 3 idle and 2 active HQs | 171 | 4,104 | -1,704 | 18.78 |
| 34 engaged battalions, 5 active HQs | 282 | 6,768 | -4,368 | 7.33 |

These estimates assume a connected starting roster and an active depot. All demand cases fit the depot's hourly cap. Local stocks start at a further 4,280 per side, with 120 per battalion and 40 per HQ. Local stock can sustain an isolated unit until it runs out. Terrain and river crossings affect the supply range. A captured or contested depot stops distributing. Only actual deliveries debit the national balance.

The V3 opening-roster test runs 30 game days with both sides idle. All 78 units stay in place, connected and fully supplied, and each national balance rises to 51,440 after 72,000 produced and 52,560 delivered. You can repeat the integration check against an installed V3 package with the following command.

```powershell
cargo test -p ech_sim free_play --lib -- --include-ignored --nocapture
```

## Verification

The 11 December 2026 Windows build passed workspace formatting, all-target
checking, Clippy with warnings denied and 1,619 workspace tests. A separate
run passed all 45 normally ignored tests. The focused Free Play run included
both tests requiring the installed V3 package. It
covered the three-day balance, country ownership after Corps and Army creation,
and a V7 save with an active battalion loan resuming through its expiry.

The native scenario browser opened Free Play as Country B, paused at tick zero,
with Side B's command tree visible. In a separate process, the game loaded a
Free Play save at tick 130 and matched uninterrupted simulation through tick
133. A Country B save written by the previous national-resources build also
matched its saved checkpoint and continuation. The Piacenza browser route
verified supply visibility, save/load and a fresh restart. These checks drove
the retained UI controls in the Windows renderer.
