# Rules assets

Reserved for Project Echelon rule definitions. The initial workspace contains no rule assets.

The standard prototype Infantry Division and Independent Infantry Brigade are
currently code-owned scenario conventions, with two standard Divisions per
faction in the playable prototype. A Division has three manoeuvre
Regiments of three manoeuvre Battalions; a Brigade has two manoeuvre Regiments
of two manoeuvre Battalions. Thus a Division has `3 × 3 = 9` manoeuvre
Battalions. Nine and four describe available manoeuvre
strength, not units that must remain permanently forward. Physical Regiment,
Brigade, Division, and Corps HQs never contribute to this count; support units
are not yet modelled. The authoritative effective-manoeuvre query works over
stable operational descendants, so frontage never hard-codes a formation size.

`HeadquartersPositioningPolicy` is also code-owned. Inclusive desired and
acceptable bands are Regiment/Brigade `1–2`/`1–3`, Division `2–4`/`1–6`, and
Corps `4–8`/`2–12` microhexes behind current responsibility. An independently
authored formation uses its effective line, a participating direct Corps
subordinate uses its derived sector, and the Corps uses the complete effective
line. Legal cells must be friendly, traversable, stack-safe, reachable, and
closer to the friendly edge than the opposing edge. Integer desired-band
penalty, summed friendly-edge distance, and stable coordinate order select the
first reachable candidate. The resulting HQ relocation is a normal movement
plan, never a teleport or combat move.

The wider acceptable bands provide hysteresis. A settled HQ or a plan toward a
still-acceptable destination is retained. A successful direct replacement,
append, or group-area HQ destination is preferred exactly while it remains
friendly, valid, rear-side, within the acceptable band, and reachable through
friendly control; otherwise it is discarded and the integer solver resumes.
All direct, append, group-area, and automatic HQ routes are friendly-only.
Focused geometry, participation, control, or membership changes enqueue only
relevant formations, and an unchanged rebuilt projection enqueues none, so
settled fronts are not rescored every tick. Supply, roads, radio range, command
bonuses, and staff quality are not inputs; they may later enter through a
separate policy/query boundary.

Frontline projection, defensive deployment, explicit Corps-line participation,
retry dependencies, responsibility priority, sector partitioning, and coverage
thresholds are versioned code-owned rules. A Corps order stores sorted stable
participant `FormationId`s separately from operational attachment and geometry.
Creation snapshots all then-eligible direct Divisions, Brigades, and independent
Regiments; a later attachment remains line-unassigned until an explicit
participation command. Removing a participant releases its Corps-line sector,
claims, dependencies, and owned routes without detaching or moving it, while a
formation that leaves the Corps is pruned deterministically.

The presentation exposes that same participation command through the reliable
`Assign to Front` / `Remove from Front` button and an optional Ctrl-click HQ
shortcut. Neither path changes the participation rules or creates a second
relationship.

One Corps-authored line is divided only among participants through integer
largest remainder, weighted by effective manoeuvre-Battalion counts and tied by
stable operational order then `FormationId`. Zero-length sectors are reserve
participants; unassigned formations receive no sector or weight. Represented
weight includes combat-capable, positive-Strength, non-defeated Battalion
leaves and ignores Organisation plus Active/Routed state. Empty frontage makes
every participant reserve; non-empty frontage with zero total represented
strength is typed unavailable. Projection and partition caches are rebuildable;
participation revision and exact participant/manoeuvre signatures prevent
unrelated movement or membership from repartitioning. Transient deployment
failures subscribe to focused occupancy, reservation, readiness, combat,
membership, order, and control changes. An unresolved order retains intent but
releases deployment claims. Attack-on-contact, supply, and offensive-plan
modifiers remain absent.
