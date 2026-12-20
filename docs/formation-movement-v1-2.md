# Project Echelon · Formation Movement V1.2

See [Command UX V1.1](command-ux-v11.md) for the current rules on replacing
assembly holds, transferring while moving and selecting independent commands.
Ctrl-double-click a second HQ to add its entire formation. Ctrl-click a card
or OOB row to toggle that command.

Start **Northern Italy — Free Play**, select a country and leave the opponent on manual for a two-sided sandbox. You can issue orders while paused. Resume to see travel and combat.

## Give an order

| Gesture in the default map tool | Result |
| --- | --- |
| Left-click a physical HQ once | Select that HQ alone. Its right-click move stays on friendly ground. |
| Double-click the same HQ without modifiers | Select its current formation. The Order of Battle (OOB), command shelf and inspector can also select a command. |
| Left-click a unit, a formation or clear ground | Select or clear selection. Existing movement continues. Use the stack list if counters overlap. |
| Right-click friendly terrain | Send the selection. A new destination replaces the accepted members’ remaining journey. |
| Shift-right-click friendly terrain | Add a leg from the retained endpoints. The current leg keeps its progress. Protected members or changed rosters can prevent a safe append. |
| Ctrl-select separate command roots, then right-click friendly ground | Allocate nearby assembly areas for up to 16 roots. Admission checks the whole batch together. |
| Right-click an enemy position | Order a local advance. For a coordinated operation select one command, such as the common Corps. |
| **Relocate → Plan formation march** | Right-click an anchor, inspect destinations and optionally override automatic facing. **Auto facing** restores the automatic choice. |
| **Confirm move** | Submit the reviewed request. The simulation checks it again. A refusal leaves prior work intact. |
| **Cancel preview** or Escape in the draft | Discard only the proposal. |
| **Relocate → Cancel move** | Release the selected formation’s current march or completed hold. Remaining duties may resume. |

A free formation normally needs one right-click. A proposal opens for duty release, excluded members or a change of operation. Read the exclusions before confirming. Each review page shows areas or individual members. The status strip reports admission. Select the command again for travel, blocked movement and arrival counts. A march keeps its eligible members at their destinations until another admitted order or an explicit release.

Use **Select combat units** to give individual Battalion orders. Geographic unit destinations use the existing move-to-contact rules. The separate Move, Attack, frontline and objective tools retain their own targeting modes. Finish or cancel a tool before using ordinary command gestures.

## Change who reports to whom

| Action with whole commands selected | Scope |
| --- | --- |
| Ctrl-right-click a friendly Corps or Army portrait, or a clearly exposed HQ | Change reporting. A lower command sent to an Army goes through an existing eligible Corps. Clicking its current immediate superior again requests independence. |
| Ctrl-right-click an exposed friendly frontline | Review joining its actual sector. A change of superior and entry into the operation appear together. An overlapping Army rail resolves to the Corps at that edge for lower commands. Corps join through the Army. |
| **Organise → Leave Frontline [V]** or **V** | Withdraw from a superior’s operation and retain the parent. For an owned line, review ending that line and its delegated sectors. |
| **Organise → Unassign Command [U]** or **U** | Request independent command. This preserves administrative parentage. **Return to organic command** is a separate action. |

Keep the Ctrl key down through release. Use an uncovered part of the line away from counter faces. A different release target, a drag, camera movement or a conflicting tool cancels the chord. Keyboard shortcuts are unavailable during text entry or modal review. A waiting handoff retains current duties and can be cancelled in Organise. No change takes effect simply because a command appears in a preview.

**Coverage matters.** A subordinate cannot abandon the final defended sector or create an unsafe gap. Supply a replacement first. A whole reserve can be released through a reviewed march. A command’s own ordinary attack can be paused while its objective remains. Clear a separate capture or hold task or finish an independent containment mission through its own controls. Engaged units stay in combat and individual orders stay protected. A proposal moving fewer than half the on-map Battalions is refused. A surviving authored line may be understaffed during an explicit march. The review warns about that loss of coverage.

## Read the map

A selected unit shows its own route. A selected command shows relevant effective descendants, including attachments. At close range a smaller command shows individual paths. Formations view groups by subordinate. Macro view selects a representative path for a smaller command. Corps and higher commands retain subordinate paths even at Macro. The representative is an actual retained route, favouring a moving HQ. Muted gold and pale routes show travel, with red reserved for blockage. Deselecting hides ordinary routes. Frontline rails, offensive objectives and battles have their own display rules.

In a safe area the physical lead HQ aims for the chosen cell. Groups assemble in connected areas around their command nodes. Threatened approaches allow more separation and move HQs behind the approach. The anchor is a reference in that case. HQ-less commands use member positions. No HQ is created. Automatic facing favours close hostile contact, then the journey or queued leg, with the prior direction retained for small changes.

An Army gives its Corps assembly areas. Corps allocate smaller areas to their effective children. Each leaf places its own members. Runtime battle groups use the existing host and loaned roster. Expiring loans leave the march when they leave its authority. A later arrival needs a new order. Army Group movement requires an existing supported hierarchy. This release adds no Army Group creation.

## Advance and hold

Select an independent command and right-click a traversable target within four micro hexes of friendly contact. A free command establishes a short local line. A command with a suitable existing line reviews the change on its own primary sector. An Army delegates the point to one Corps. A supported Army Group chooses a nearby effective Army. Other sectors retain their responsibilities. A separate pocket still needs its own orders.

If you are already marching or holding an assembly, select the command that issued that march. The review shows how many members will leave it. Ending an Army march releases the entire march, including the Army HQ. Only the Corps assigned the point executes the attack. A subordinate cannot end a march that also covers other branches.

The capture-and-hold order retains the objective while the regular planner deploys, checks resistance and coverage, conducts combat, recovers and considers limited local exploitation. Open **View task** or the offensive inspector for the current wait reason. A failed contact requires explicit reactivation. Capture can transition to holding and securing. Losing a held point does not authorise a new attack.

A Regiment without independent operational authority can use a bounded tactical group advance. Eligible lower commands can queue a tactical advance over direct queues. A Shift order cannot silently turn a coordinated march, a higher command or a live operation into separate tactical queues. Finish the march or use the reviewed point order. For a distant target, first stage nearer the boundary.

## Try the paused reviews

Choose **Developer / Legacy → Gameplay review → Formation movement and command**. These openings use the normal Free Play map, simulation commands and save identity.

| Review key | What to try |
| --- | --- |
| `march-release` | Inspect eight members leaving routine duty. Confirm, run to arrival, then redirect. |
| `march-join` | Ctrl-right-click an exposed sector. Confirm the combined assignment. Press V to review withdrawal and check the retained Corps. |
| `march-army-move` | Send the newly formed Army to friendly terrain. Inspect the two Corps and their physical HQs. |
| `march-advance` | Confirm the point at (1, 2), resume and inspect contact and the hold. |
| `march-direct`, `march-regiment`, `march-organic`, `march-brigade` | Compare physical and virtual anchors. |
| `march-army`, `march-corps`, `march-pending` | Test reporting changes without automatically joining an operation. |
| `march-full`, `march-duty`, `march-partial`, `march-load` | Inspect a full destination, a protected order, partial assembly or a restored march. |

For a direct launch in PowerShell, use the installed V3 asset directory.

```powershell
$env:ECH_FRONTAGE_REVIEW = 'march-join'
cargo run -p ech_app -- --scenario=free-play --faction=A
Remove-Item Env:ECH_FRONTAGE_REVIEW
```

## Future policy work

Commander traits could affect how much evidence a commander requires before committing reserves. Staff quality could affect preparation time and the number of coordinated sectors. Initiative could affect the timing of a permitted local response. These would need versioned simulation rules, persisted decisions and deadlines, a clear override path and replay tests. They must respect the existing country grant, failed-contact latch, coverage, objective and exploitation limits. No trait, staff or initiative modifier is applied here.

See the [verification and screenshots](formation-movement-v1-2-acceptance.md) and [performance results](formation-movement-v1-2-performance.md).
