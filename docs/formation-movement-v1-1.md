# Project Echelon · Formation Movement V1.1

Start **Northern Italy — Free Play** from Scenarios, or run
`cargo run -p ech_app -- --scenario=free-play --faction=A`. The game starts
paused. You can give orders before starting the clock.

## Move a formation

1. **Double-click its HQ** or select one whole Division, Brigade or Regiment
   in the Order of Battle. One click on an HQ selects just that physical
   unit. For an organic Regiment with no HQ, use its formation row.
2. **Left-click open friendly terrain** with no map tool active. Aim at the
   desired HQ position or the centre of the Regiment's assembly area.
   The hover marker indicates a candidate cell. Release the button on the
   same cell for a route and capacity check. An intact march goes straight
   to the order queue. Resume the clock to see members travel and hold.
3. **Left-click again** to redirect a moving formation or move it after
   arrival. A rejected destination leaves the previous order intact.
   **Shift-left-click** adds a leg for an intact formation. The limit is
   16 outstanding waypoints per member. A changed, interrupted or partial
   roster can require a fresh march.

**Relocate → Plan formation march** opens the route, assembly and facing
controls. Use this panel to aim at a cell occupied by a selectable unit.
The normal map click gives counters, stack lists, UI, camera gestures and
active tools priority. Use the existing combat controls for hostile entry.

**Review before confirming** if anyone must stay behind. Page through
the duties and destinations. Protected orders continue, including combat,
manual movement, reserves and operational assignments. A protected source
HQ can block the whole order. **Cancel preview** discards a draft.
**Cancel move** releases the displayed march or arrival hold.

[See the direct move](images/formation-movement-v1-1/direct.png) ·
[Regiment without HQ](images/formation-movement-v1-1/organic.png) ·
[Protected members](images/formation-movement-v1-1/protected.png)

## Change command

| With whole formations selected | Result |
| --- | --- |
| Ctrl-right-click a friendly Corps portrait or exposed HQ | Request transfer to that Corps. |
| Ctrl-right-click an Army portrait or exposed HQ | Existing Corps report directly. Lower commands go to eligible existing Corps. |
| Press **U**, choose **Organise → Unassign**, or Ctrl-right-click the current immediate superior | Return eligible commands to **Independent Commands**. |
| Select the newly assigned formation and choose **Join frontline** when offered | Review deployment separately. An offensive roster also needs explicit admission. |

Ctrl-select for a batch. Check the proposed reporting lines before
confirming. A single idle transfer can complete immediately. A duty change
opens the handoff review. If withdrawal must wait, inspect the reason in
**Organise** and use **Cancel pending handoff** to abandon the request.
Existing reporting lines remain in force until completion.

The Army considers the strongest arrivals first, counting current effective
manoeuvre Battalion strength. It picks the least loaded eligible Corps,
breaking ties by stable formation ID. No Corps or HQ is created. Select
already assigned and incoming commands separately if the target is the
immediate superior of only part of the selection. For stacked HQs use the
portrait. For Battalion transfers and temporary loans use the existing
Organise, drag-and-drop or battle group controls.

[Army allocation](images/formation-movement-v1-1/army.png) ·
[Independent again](images/formation-movement-v1-1/independent.png) ·
[Pending withdrawal](images/formation-movement-v1-1/pending.png)

## Try a paused example

Open **Developer / Legacy → Gameplay review → Formation movement and command**.
The same openings accept `ECH_FRONTAGE_REVIEW` with the Free Play launch above.

| Opening key | What to try |
| --- | --- |
| `march-single` | Compare a selected physical HQ with a double-clicked formation. |
| `march-direct`, `march-brigade`, `march-regiment`, `march-organic` | Click a clear friendly hex with the preselected command. |
| `march-repeat` | Queue or replace an existing move at tick 12. |
| `march-duty`, `march-full` | Inspect a protected Battalion or a full destination. |
| `march-army` | Send the selected Division to the Army with two Corps. |
| `march-corps` | Change Corps or unassign the selected Division. |
| `march-pending` | Inspect a transfer and join waiting on its superior's shared march. A reporting change alone can now retain compatible movement. |

See the [verification record](formation-movement-v1-1-acceptance.md)
and [paired simulation measurements](formation-movement-v1-1-performance.md).
