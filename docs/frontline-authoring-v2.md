# Project Echelon · Frontline authoring V2

## Drawing in Northern Italy — Free Play

Select an eligible formation and choose **Draw front**. An existing owner has **View front** instead. Pick the friendly control boundary, review the preview, then choose **Confirm** or press Enter. Releasing the mouse never sends an order.

| Tool | Gesture | Preview |
| --- | --- | --- |
| Freehand (default) | Drag along the boundary. | Fills skipped connected edges. Backtracking, a failed extension or an off-line release keeps the last valid chain. |
| Endpoints | Click a start edge, then an end edge. | Shows the shortest supported connected path. The first click alone cannot be confirmed. Exact edge IDs settle ties. Use Freehand for a different arc. |
| Automatic | Click one edge. | Grows a local open stretch in both directions. The limit is two edges per current manoeuvre Battalion, clamped to 2–32. An empty roster has no suggested front. This is a drawing aid and makes no coverage promise. |

The green line and cyan **S** and gold **E** handles remain visible over counters. Red marks a rejected proposal. The instruction strip explains whether a valid chain was retained. A draft can pass the initial checks and still fail at command admission.

- Drag either handle, or choose **Start** or **End** and click the new location. Drag inward to shorten or outward to extend. A press without a drag leaves the endpoint in place.
- For an existing order, choose **Edit front**. The initial draft follows the current resolved primary when available, otherwise the reference. Choose **Replace** to start over. A missed press leaves the old preview intact.
- **Undo** (Ctrl+Z) and **Redo** (Ctrl+Y or Ctrl+Shift+Z) retain up to 32 local steps. **Cancel** or Escape leaves the current order alone. Text and popup focus retain their keyboard and pointer input.
- Select an Army for its master and immediate Corps. Select a Corps card for its lower assignments. Coincident rails follow the focused owner. Edit a delegated sector through the Army. Use the existing Organise and handoff controls for membership changes.

## What is authoritative

All three modes submit the existing defensive creation or geometry replacement command. The client indexes the current faction's territorial boundary by exact corner and world bin, rebuilding on control or faction changes. The camera casts through the cursor tolerance and height range. Only nearby segments are projected into logical screen pixels. The snap radius is 18 scaled pixels, clamped to 12–30. DPI, viewport size, camera movement and tilt do not require a graph rebuild.

Interpolation examines at most 196 discovered vertices before abandoning the search. A single sample can add up to 96 edges and at most four times the direct friendly-cell distance plus six. Use shorter strokes around a long bend. An ambiguous path stays provisional. A disconnected jump, complete loop or implicit loss of the prefix cannot replace a valid draft. The graph helper uses exact vertices and the simulation checks the resulting edges. No preview drives pathfinding, combat or deployment.

Confirmation rechecks the owner, order and participation revisions and the current boundary. A late rejection keeps the local undo history. Simulation edits run on a private candidate. The accepted result preserves the primary lineage, order IDs, applicable operation records and participant ownership. A canonical direction reversal follows the old geographic order of Corps. Unaffected Corps keep their scopes. Unsupported topology, insufficient indivisible frontage, conflicting duties, or a newly worse critical coverage window can reject the whole edit.

A supported Army scope must account for the ordered contact edges exactly. Two edges on one friendly hex are still separate contacts. During an unsupported split the Army retains its historical allocation, reports the multi-component state and withholds current delegated authority. A supported merge can recover without creating new orders. The client retains complete committed geometry through pending replacement. Committed unresolved results use warning geometry. An incomplete conversion cannot publish a partial replacement.

**Responsibility** describes who owns a contact. **Occupancy** describes who is physically there. **Coverage** uses available and incoming participants and combat power. A complete allocation can still have thin or empty windows. Labels avoid panels and actual projected counters, and can be omitted where no safe slot fits. The inspector and command cards remain available. Manual paths stay visible. Automatic routes follow the selected executing formation or units, HQ positioning follows selected units, coincident HQ links draw once, and only the focused offensive plan adds its approach arrow.

## Reproducing the defects

Baseline revision `160a4090`. Use a fresh paused Free Play session. In Independent Commands select the first four founding roots (110, 112, 115 and 130 for A, or 210, 212, 215 and 230 for B). For B form a Corps from the first two before forming the Army with the others. Select the Army card, choose Draw front and centre on (0, −2) near Piacenza. The test boundary consists of NE and E edges of (0, r) for r = −3 through 0. B follows the reverse edges on its own side.

| Case | Original observation | V2 check |
| --- | --- | --- |
| A, 1920×1080 | Press near (1037,492), move to (821,491), release 120 px right. The eight-edge draft silently shortened to four and stayed confirmable. | Eight edges retained, explicit shortening available. |
| B, 1280×720 | Press near (739,331), move to (887,332), release 120 px down. All eight edges remained but Confirm was disabled. | Eight edges retained and confirmable, including behind a counter. |
| First edit press outside contact | The original preview vanished before any valid sample. | A missed press preserves the draft. |
| Army edit with two Corps | The replacement command returned an operational conflict, including with an active plan. | An admitted edit retains the master and child IDs. A conflict leaves the original in force. |
| Sector with one of two same-hex edges removed in a test | A position-only audit could still report complete. | The exact-edge audit detects the missing contact and withholds misleading sector accents. |

The native route uses Bevy button states and window coordinates projected from known world points. It exercises actual runtime UI hit testing, map input, rendering and the player command queue. Camera focus, country setup and pointer injection are instrumented. The separate operational probe stages a sampled line to compare hierarchy and movement presentation. Neither is a physical mouse session.

## Repeatable checks

Use the installed V3 package. The following PowerShell route uses new preference, capture and save directories. Set `ECH_REINFORCEMENT_COUNTRY` to `B`, `ECH_REINFORCEMENT_CORPS_FIRST` to `1` and `ECH_STRATEGIC_WIDTH` to `1280` for the second case. Set `ECH_REINFORCEMENT_SCALE` to `1.25` to exercise enlarged UI.

```powershell
$dir = Join-Path $PWD ("target/frontline-v2/" + [guid]::NewGuid())
$env:ECH_REINFORCEMENT_CAPTURE = $dir
$env:ECH_FRONTLINE_ROUTE = '1'
$env:ECH_STRATEGIC_WIDTH = '1920'
& .\tools\launch_echelon.ps1 -Scenario free-play -SaveDirectory "$dir/saves" -PreferenceDirectory "$dir/prefs" -Wait
```

Run these filters from a separate shell. The matrix uses real Free Play data, synthetic edge samples and isolated, in-memory control changes for the bend and mountain pocket. It covers 48 combinations across both sides, Army and Corps, the three modes and four terrain or boundary cases. It also compares selection against overlapping master and child geometry.

```powershell
cargo test -p ech_app -- frontline occupied_hex --include-ignored --nocapture
cargo test -p ech_sim --test command_reinforcement -- --include-ignored --nocapture
cargo test -p ech_sim --lib -- topology contact_audit army_partition army_edit offensive_execution retreat fallback reserve handoff --nocapture
```

### Work observations

On the development machine in an unoptimised debug build, the 87-edge border index took about 3.2 ms for A and 5.6 ms for B. A thousand repeated cached picks at one projected point took 27.2 and 28.5 ms respectively. These single-run observations include concurrent development work and are not frame-time guarantees. The active Free Play edit from eight to ten edges performed no projection in preflight. Confirmation reprojected the master and one affected Corps. The Corps kept 13 and 12 participants. Their three and two coverage gaps were genuine, with zero critical gaps and no missing or overlapping delegated edges.

A separate 240-frame Free Play debug run at 1920×1080 measured median frame intervals of 40.8 ms idle, 41.7 ms while panning, 39.4 ms while searching the OOB and 43.4 ms at speed 4. The last window covered 84 ticks, with median 0.051 ms and p95 0.532 ms per tick and zero recorded backlog. This measures the existing room benchmark, without a live mouse gesture. The debug renderer still has a substantial frame interval.

The deterministic sustained offensive check observed 28 contact generations over 1,200 ticks, verified combat indexes every tick and compared 120 repeated paused observations against unchanged state and work counters. The split/merge check changes (1, −1), (2, −1), (2, 0), (2, 1), (1, 2) to A and then (2, 1) to B with one tick per change. It checks retained child identities, unsupported split behaviour and recovered exact scopes.

The delivery workspace contains `target/frontline-v2/gallery.html`, the original captures and `target/frontline-v2/verification.md`. These local artifacts are outside source control. The existing V3 candidate river warning still reports 66 unresolved shared sides. The mandatory Po topology is complete. No terrain or river data was changed.

## Short physical acceptance checklist

1. Draw across a counter, briefly leave the line and release off contact. Check the retained highlighted chain before confirming.
2. Try the same area with Automatic and Endpoints. Resize, zoom and tilt, then adjust both handles. Check Undo, Redo and Cancel.
3. Start a gesture over a panel or popup. Verify it cannot draw through the panel. Confirm a separate valid draft with Enter.
4. Select the Army, then each Corps. Compare the labels and assigned duties with the inspector. Check an unsafe edit preserves the order.
5. Resume play, observe changing contact and inspect a gap. Check that a pending or unresolved line remains discoverable and that manual and reserve duties survive supported edits.
