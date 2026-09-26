# Microhex stack counters and Battle Window V2

Project Echelon close-view counters are presentation groups of physical units
at one authoritative microhex, for one faction, type and current activity.
They are not formations or command rosters. The prototype currently supports
infantry battalions and physical HQs; no armour type or combat rule was added.

## Controls

- Click a micro counter to inspect its members in the existing stack tray.
  This changes the inspected hex, not the selected command roster.
- Click a member to select its stable UnitId. Existing Shift selection,
  inspector and OOB behavior apply. Formation selection remains explicit.
- Local overflow opens all members of that faction's microhex. The crowded
  stacks control cycles stacks whose counters could not fit on screen; `*`
  flags selected units and `!` flags routing/withdrawal. Each click browses
  one local stack, without panning or issuing an order.
- Hover a counter for identity and effective/organic command details.
- Activity is written out with a symbol: attacking, defending, moving,
  blocked, holding, withdrawing or routed. An idle unit is not called a
  defender. Operational reserve commitment and battle reserve membership are
  additional factual annotations.
- The existing Auto/Macro/Micro control and projected-size hysteresis are
  unchanged. Micro counters disappear in macro mode; macro summaries retain
  their existing meaning and selection behavior.
- Click an engagement marker to open that stable battle ID. Overlapping
  markers retain their existing click cycling. New engagements never open or
  replace the window automatically.
- The battle title bar drags the window; Pin retains ended battles; X closes.
  Use the wheel or Prev/Next to page bounded participant rows. Click a unit
  row to inspect that unit, or a formation heading to explicitly select the
  whole current formation. Centre is the explicit camera navigation action.
  Attackers/Defenders explicitly select the permitted current participants
  on that side; they do not give control of enemy units.
- Clicking the battle window gives it gameplay-shortcut focus. Click the map
  to restore gameplay shortcuts. Escape releases UI focus; a subsequent
  Escape closes the battle window. Panel-origin drags and release frames
  remain captured.

## Meaning of the battle data

Attacker and defender columns show current effective command grouping, with
organic parentage separately available in tooltips. Sections distinguish
engaged battalions, participants explicitly recorded as battle reserves and
participants no longer engaged. Distant operational reserves do not enter
the battle reserve section.

Unit bars show current strength/maximum strength and current
organisation/maximum organisation. Side condition covers current engaged
and battle-reserve members only. Strength is the ratio of summed current to
maximum strength; organisation reuses the existing maximum-strength-weighted
readiness calculation. Missing or hidden information stays unavailable.
These values are current condition, not casualties or win probabilities.
The multi-axis value is the existing combat-rule modifier, not a predicted
advantage. No weather, tactics or historical location names are invented.

The window uses retained Bevy UI nodes, original text/geometric symbols and
a compact metadata banner. The reference images were not supplied and no
terrain illustration asset was available; the banner is an intentional
functional fallback. There is no per-window camera or new asset dependency.

## Boundaries and verification

All changes are in `ech_app`. No simulation rules, clocks, frequencies,
terrain assets, pinned dependencies or administrative OOB edges change.
Visibility is filtered before building view data, and stale row actions
recheck current identity and permissions. The prototype's existing visibility
policy is faction based; this work does not introduce a fog-of-war model or
multiplayer authority framework.

Counter facts use occupancy, combat and shared duty indexes. Position counts
follow authoritative occupancy even while a mesh interpolates movement.
Changes invalidate cached facts; camera frames project summaries. Explicit
duty transactions without focused invalidation use a conservative refresh.
Engagement revisions also refresh their participants, covering reserve
promotion even when the usual changed-unit notification omits the promoted ID.
The battle inspector caches participant data separately from page/pin state.
Rows and map counters are pooled and bounded.

Native before/after captures and optimized measurements are recorded in
[the measurement report](../artifacts/micro-stacks-battle-v2/measurements.md).
The probe uses the same prepared battle, camera, resolution and Speed 1 for
each panel-closed/open case. Its PostUpdate interval also includes SpawnScene,
UI, layout, transforms and visibility; it is not isolated UI-only CPU time.
