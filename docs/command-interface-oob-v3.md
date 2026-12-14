# Project Echelon command interface and Order of Battle V3

## Delivery checklist

- [x] A. Inspect the V2 room, capture the starting point, establish identity and input contracts.
- [x] B. Group higher commands horizontally and open compact rosters above the shelf.
- [x] C. Browse the same force through four OOB views.
- [x] D. Unify selection, assignment, operational feedback and keyboard access.
- [ ] E. Exercise the native routes, compare performance and run regression checks.

## Starting point and boundaries

Baseline `c02f65a` had a paged shelf with equal space for Regiments and Armies. Lower commands displaced useful destinations. Its independent notification opened the organisation manager, whose list intentionally omitted acknowledged roots. The OOB retained a bounded row pool but exposed only the hierarchy. A collapsed branch could hide a search or selection target. The initial 20,000-unit debug fixture measured 0.27 ms median idle and 161 ms for a quiet update with a full summary refresh. The simulation step alone took 0.074 ms. This fixture has no combat or rendering.

The shelf and manager tracked different presses. A unit report showed current duty, which can be unassigned even when the Battalion belongs to a Regiment. Transfer mode hid the detachment action. The manager already had a validated destination chooser and review, including pending handoffs and release of loans. Reuse those decisions.

- Render a command from its stable FormationId, actual kind and effective children. Count each manoeuvre UnitId once. Physical HQ ownership and shared hosting are distinct. Show a unit profile only from simulation data.
- Keep map and unit selections physical. Only the proposal adapter resolves a single physical Battalion to its existing command record. Preserve country checks, command revision checks and the authoritative preview at confirmation.
- Use one HUD rectangle per surface, clipped button geometry and one owner for a press through release. Search takes keyboard priority. A cancelled drag cannot issue an order.
- Keep selection, expansion, filtering, highlights and display colours local. Inspect retained state without executing plans. The simulation owns personnel, command appointments, operational duties, admission and persistence.

## Using the shelf

Click **Independent** on the shelf or the national **Independent Commands** alert. The alert counts outstanding decisions. The roster includes higher roots, Battalions and commands deliberately kept independent. **Form a command** means the current roster has no suitable superior. Select eligible formations and use **+ New Army** or **+ New Corps** to review creation. The alert can disappear while the roster remains useful.

Select an Army to see its Corps alongside it. Select a Corps for its direct reports. **Reports** also works on lower commands with children. A named “Independent” Brigade can be attached to a Corps. Read the reporting status beside its name. Use **All** on the shelf to go up, or **Close** on a roster to return to the order toolbar. At the shortest window size, close the roster and toggle **Panels** to expose the full shelf.

### Detach and restore a single Battalion

1. Select its **II** row. Check the inspector says one unit and zero formations.
2. In the right-hand **Overview**, look immediately below the tabs. Check **Reports to**, then click **Detach to independence**. The same action is in **Organise** above the Order of Battle. If choosing a destination, click **Cancel assignment** first.
3. Check the review names just the one Battalion and click **Confirm**. A pending request leaves the old duties in place until it completes.
4. The organisation panel stays open. Click **Return to organic command**, then **Confirm**. If you closed the panel, reselect that Battalion to find the same action in **Overview**. A temporary group loan uses **Release temporary attachment**.

The inspector’s current duty and the command relationship are separate. A Battalion with no destination can still report to its Regiment.

## Finding the right row

| View | Rows | Use |
| --- | --- | --- |
| Hierarchy | Effective parent and children | Expand the small + beside a designation. **Reveal selected** shows a hidden selection and its superiors. |
| Formations | Commands grouped by echelon | Filter to one echelon. Read the superior on the second line. |
| Units | Each physical Battalion or HQ once | Pick an actual unit. An HQ shared by commands has just one physical owner. |
| Independent | Roots with no effective superior | Includes deliberately independent commands. The national notification has a narrower meaning. |

Use the **+** and **−** beside search to adjust the dock. Hover a row for its full name, reporting line and displayed identity. Search for a name, designation or an exact ID such as `#F110` or `#U1001`. The unit overview shows its current superior and, if different, its organic parent. A physical unit range never silently selects whole commands.

| OOB keyboard focus | Action |
| --- | --- |
| O | Open or close the browser |
| Tab, Ctrl+F | Switch between list and search, or enter search directly |
| Ctrl+Tab | Cycle views |
| Ctrl+E, Ctrl+T, Ctrl+S, Ctrl+L | Cycle echelon, unit type, status or relationship. Hold Shift to cycle backwards. |
| Ctrl+Backspace | Clear the search while typing, or clear all filters in the list |
| Up, Down, Home, End, Page Up, Page Down | Move list focus |
| Left, Right | Collapse or expand a branch |
| Enter, Shift+Space | Select one row or a range |
| Space, double-click | Locate the unit or headquarters |
| Escape | Release list or search focus |

The browser retains the catalogue until identity, membership, group or visibility changes. It refreshes summaries for visible rows on demand. A status filter needs facts for the entire candidate list. Static name and identity filters reuse the catalogue. Switching tabs keeps separate scroll positions and follows a newly selected identity.

## Commands and shortcuts

| Input | What happens |
| --- | --- |
| Left-click | Select the row or counter. A physical selection remains a unit selection. |
| Ctrl+click, Shift+click | Toggle a selection, or select a range within a list. A physical range uses unit identities. |
| Double-click an OOB row, roster row or shelf card | Centre the physical unit or locate the command HQ if present. Map stacks retain their existing picker. |
| Right-click a destination, drag to it, or press Shift+Enter with it focused | Propose the selected sources to that command. The same review is available from **Organise** → **Transfer to…**. |
| Hold a drag over a collapsed command or at a list edge | Expand or page after a short delay. Point to the desired row again if it moved. |
| Drop onto **Independent** | Review detachment. Release in empty space or press Escape to cancel. |
| Up, Down, Page Up, Page Down, Enter in the roster | Navigate and select. Ctrl+F focuses roster search. Escape leaves search or closes the roster. |
| Tab, Shift+Tab, Enter or Space | Move focus between visible buttons and activate the focused button outside list or text navigation. |
| Ctrl+0…9, Alt+0…9 | Store a selection in one of ten local slots or recall it. Store an empty selection to clear a slot. Country and session changes clear all slots. |
| 1…5, Space outside focused UI | Set speed or pause and resume. |

**Organise** provides **Select all eligible** and **Clear selection**. A + marks an available destination, ~ means an extra choice, handoff or separate operational admission, and × marks a rejection. Read the reason on the destination. Confirmation rechecks the actor, selection, membership and duties. A changed proposal needs a fresh review.

To try this in Free Play, select the first two Divisions, the independent Brigade and the independent Regiment. Review **+ New Army**. You should get one Army with two Corps and 25 manoeuvre battalions. Select the remaining 3rd Infantry Division and right-click the Army. Its Corps chooser suggests the smallest eligible roster and breaks ties by stable identity. Choose either eligible Corps, check the before and after counts, then confirm. The Army should now have 34 battalions.

Membership changes do not automatically add participants to a running operation. Use **Join frontline** when offered for a new reporting formation or **Organise** → **Join operation** for a supported handoff. **Remove from operation** changes duties while preserving the reporting line. The operations toolbar's **Participants** selects the units in the current plan. **Battalions** selects the command's effective manoeuvre units. Check the selection summary before issuing any order.

Command accents are deterministic. The coloured edge links a command to its counters without changing country colours or terrain. Commander policy indicators refer to the command's current authority. Open **Commander intelligence** to see retained recommendations, their status and permitted actions. A vacancy is shown explicitly.
