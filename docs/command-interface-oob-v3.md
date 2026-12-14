# Project Echelon command interface and Order of Battle V3

## Delivery checklist

- [x] A. Inspect the V2 room, capture the starting point, establish identity and input contracts.
- [ ] B. Group higher commands horizontally and open compact rosters above the shelf.
- [ ] C. Browse the same force through four OOB views.
- [ ] D. Unify selection, assignment, operational feedback and keyboard access.
- [ ] E. Exercise the native routes, compare performance and run regression checks.

## Starting point and boundaries

Baseline `c02f65a` had a paged shelf with equal space for Regiments and Armies. Lower commands displaced useful destinations. Its independent notification opened the organisation manager, whose list intentionally omitted acknowledged roots. The OOB retained a bounded row pool but exposed only the hierarchy. A collapsed branch could hide a search or selection target. The initial 20,000-unit debug fixture measured 0.27 ms median idle and 161 ms for a quiet update with a full summary refresh. The simulation step alone took 0.074 ms. This fixture has no combat or rendering.

The shelf and manager tracked different presses. A unit report showed current duty, which can be unassigned even when the Battalion belongs to a Regiment. Transfer mode hid the detachment action. The manager already had a validated destination chooser and review, including pending handoffs and release of loans. Reuse those decisions.

- Render a command from its stable FormationId, actual kind and effective children. Count each manoeuvre UnitId once. Physical HQ ownership and shared hosting are distinct. Show a unit profile only from simulation data.
- Keep map and unit selections physical. Only the proposal adapter resolves a single physical Battalion to its existing command record. Preserve country checks, command revision checks and the authoritative preview at confirmation.
- Use one HUD rectangle per surface, clipped button geometry and one owner for a press through release. Search takes keyboard priority. A cancelled drag cannot issue an order.
- Keep selection, expansion, filtering, highlights and display colours local. Inspect retained state without executing plans. The simulation owns personnel, command appointments, operational duties, admission and persistence.
