# Project Echelon · Presentation Scalability V2

Start **Northern Italy — Free Play** paused. Leave the top-strip view button on
**Auto** and scroll over the map. The label shows the active level. Start over
open ground or a counter. A panel, list or modal takes the wheel while the
pointer is over it. Middle-drag pans across map counters.

## Five-minute guided check

Use the [installed V3 runtime package](northern-italy-v3-package.md).
Open **Scenarios → Developer / Legacy → Gameplay review · Free Play →
Tactical Formation AI V1.2**. Choose **Lend Battalions and return them
(Auto, stacks and Parent)**, then **Guided play**. The review key is
`v12-loan`. [Opening](evidence/presentation-scalability-v2/choice.png)

| Time | What to do | What to check |
|---|---|---|
| 0–1 min | Keep the clock paused. Wheel down one notch at a time over open ground. | Watch the label pass Regiment, Division and Corps on the way to Regional. The selected 2nd Division keeps all nine Battalions and its HQ. |
| 1–2 min | Wheel back to Tactical. Use **Find** to locate the shared hex at (−5, −1). Hover over its counter and click it. | A count of two represents two physical HQs. Both appear in the [member list](evidence/presentation-scalability-v2/stack.png). If another face overlaps, choose the local group. |
| 2–3 min | Click the 1st Infantry Division HQ row once. Then choose **Parent**. | The [single physical HQ](evidence/presentation-scalability-v2/hq.png) is U1090. [Parent](evidence/presentation-scalability-v2/parent.png) selects Division F110, including its Battalions elsewhere. A double-click on the HQ row also promotes it. |
| 3–4 min | Select U1020 at (−8, −2). Ctrl-right-click the shared HQ at (−5, −1), choose 1st Division F110 and confirm the temporary loan. | Check the effective host in the inspector. The Battalion keeps its physical position. Zoom out and verify that the old command no longer counts it as an effective member. |
| 4–5 min | Return to Tactical. Choose **Preview dissolve**, then **Confirm dissolve**. Hover over a disabled control, then Tab through enabled buttons. | U1020 reports to the 2nd Division again. Check the guidance on restoring eligibility. No unintended movement or new front should have appeared. |

**Skip** advances the instructions without credit. The guide reads actual
selection, view, receipt and membership changes. You can practise the same
gestures with guidance turned off.

## Read the map

| Auto level | Meaning of the counter | Zoom out at or below | Return at or above |
|---|---|---:|---:|
| [Tactical](evidence/presentation-scalability-v2/tactical.png) | Physical Battalion, HQ or stack on one hex | 72 | 84 |
| [Regiment](evidence/presentation-scalability-v2/regiment.png) | Nearby members of a Regiment or independent command | 53 | 60 |
| [Division](evidence/presentation-scalability-v2/division.png) | Local Division, independent Brigade or smaller command | 36 | 41 |
| [Corps](evidence/presentation-scalability-v2/corps.png) | Local Corps or the real smaller command where no Corps exists | 23 | 27 |
| [Regional](evidence/presentation-scalability-v2/regional.png) | One side's presence in the loaded macrohex, with its leading Army or Corps where one exists | — | — |

The two thresholds in each row apply to the boundary with the next row.
They use the projected microhex diameter in UI pixels, adjusted downward
by up to 8% for local density. The gap keeps a small wheel movement or
camera pan from repeatedly flipping the view. Large wheel movements can
cross several boundaries in one frame.

**6/9** means six local Battalions out of nine currently on the map in that
effective formation. It includes reserves. HQs are separate. A formation
can have several local counters, anchored to occupied cells. A temporary
loan follows the current chain until return or expiry. A missing denominator
shows **?**. At Regional, **BN** counts the side's local Battalions across
commands. A plus after a command label means other commands contribute.
Open the breakdown for details. An independent force stays independent.

Click the view button to cycle **Auto → Macro totals → Formations →
Tactical → Auto**. Formations pins the Regiment grouping. Forcing Tactical
at regional distance can crowd the screen. Switch back to Auto to read the
map. **Terrain only** changes the tint and leaves ownership and borders intact.

## Choose recipients

- Hover over a stack for up to four entries with IDs, parents, strength,
  organisation and duty. Click for a list with up to six rows per page.
  Use the arrows or wheel over the list. **Groups** switches between
  overlapping faces. Click outside or choose **Close** to dismiss it.
- A single click on a lone unit selects it. Ctrl-click a row to toggle it.
  **Select all** covers the chosen list across pages. Ctrl or Shift adds
  eligible members on the same side. Box-select across the centres of
  counters. At aggregate zoom a rectangle uses physical locations.
- The local list and the full command roster answer different questions.
  Use **Parent** or double-click a formation to select the command.
  Check the addressed count before ordering. Shared ancestors are counted once.
- Right-click to move or advance, Shift-right-click to queue and
  Ctrl-right-click a friendly command to review a transfer. A loan or
  handoff needs confirmation. Manual recipients keep their hold until
  **Resume plan** releases it. See [direct orders](player-command-authority-v1.md).
- Hover briefly for [contextual help](evidence/presentation-scalability-v2/help.png).
  Tab and Shift-Tab focus enabled buttons. Enter or Space activates a focused
  button. **F1** opens the controls reference. **O** opens the hierarchy.
  Existing rich panels still show live information such as command eligibility.

The design took cues from [player discussions of stacked units](https://www.reddit.com/r/hoi4/comments/1ipx9b7)
and [a controls guide](https://steamcommunity.com/sharedfiles/filedetails/?id=1226393187).
The exact local list, physical HQ distinction and command promotion follow
Project Echelon's own hierarchy and order rules.

See [test results, profiles and limitations](presentation-scalability-v2-verification.md).
