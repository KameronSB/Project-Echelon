# River Crossing Mechanics v1

River mechanics are enabled only by the labelled **Northern Italy V3 - River
Crossing Sandbox v1** scenario. The existing V2, V3 preview, V3 command sandbox
and balanced V3 encounter keep their original river-off policies, scenario IDs
and save bindings. Existing canonical river assets are consumed unchanged.

## Authoritative source and scope

`ImportedRivers` validates exact shared-side cell identities, reciprocal sides,
corner geometry, source references, the active footprint and mandatory Po
continuity before loading candidate data. `RiverCrossings::from_imported`
requires the complete canonical candidate schema and an exact active-coordinate
match to the loaded simulation map. It indexes validated lookup results once;
the renderer, line widths and visible overlays never establish simulation edges.
The legacy display-only river schema cannot enable mechanics.

Presence is symmetric across an edge. Within validated coverage, an omitted
selected-policy side is absent; an unresolved source side or a side outside the
validated footprint is explicitly **unknown**. Unknown sides receive no proxy
cost or penalty. This is a conservative missing-data policy, not a claim that
those sides contain no river. Width, depth and bridges remain unknown. Rivers
do not make traversable land impassable and never replace terrain/water legality.

## Versioned balance assumptions

`RiverCrossingRules::v1()` is authoritative simulation tuning:

| Imported proxy class | Extra movement ticks | Across-edge attack remaining |
|---|---:|---:|
| 1 | 3 | 85% |
| 2 | 6 | 70% |
| 3 | 12 | 55% |

Each tick is fifteen simulation minutes. These classes are the existing source
selection/rank proxies; they are not inferred physical widths, bridge counts,
engineering capabilities or historical crossing rates. The added 45/90/180
minutes are provisional operational delays. They are additive to destination
terrain/elevation and existing contact friction. Class and tuning belong to the
scenario/rules fingerprint. Changing tuning starts a different bound session;
there is no frontend policy toggle or runtime hidden tuning.

For combat, each active attacker first receives ordinary Strength scaling, then
its own origin-to-target crossing fraction, with integer rounding upwards. The
ordinary multi-axis pressure bonus applies once to the sum. Same-bank and unknown
attackers retain 100%; reserves contribute only when actually promoted. Defenders
receive no tile-wide river bonus. This same value function supplies the existing
faction-aware offensive estimator and actual combat loss budget.

## Shared movement and continuation

The existing route search and movement executor use one shared edge duration.
Manual queues, move-to-contact projections, group-area assignment, defensive and
offensive routes, headquarters positioning and formation relocation all consume
the same indexed crossing addition through their existing path helpers. A route
can choose a cheaper detour. The accepted unit inspector reads this same duration
breakdown without routing or changing orders. Remaining-time estimates count an
in-progress edge's saved countdown once and price only subsequent edges.

Existing combat retreat and victorious tactical advance remain instantaneous
entry transitions; v1 adds no separate movement executor or crossing timer to
them. Retreat still requires friendly control, terrain legality and capacity,
then prioritises hostile adjacency and separation. River-on retreat uses the
shared full edge duration as the next tie-break before capacity/coordinate;
river-off ordering is unchanged. Victory advance retains its existing
capacity-safe entry rule after combat, whose outgoing attackers already paid
the across-edge combat penalty.

The immutable river index is excluded from the encoded `GameState` just like the
immutable map. River-off saves keep the exact existing version-one envelope and
state layout. River-on saves use envelope version two with the complete versioned
rule values and river-index/map digest. Restoring requires independently loaded
canonical data with the same index and tuning. A legacy save cannot acquire
rivers, and a river-on save cannot be restored as river-off. Countdown, orders,
history, OOB, administrative/operational attachments and leases retain their
ordinary authoritative snapshot semantics. Restoring runs no scenario orders,
pathfinding or planner solvers.

## Verification and work bounds

`cargo test -p ech_sim rivers::tests -- --nocapture` covers negative coordinates,
symmetric sides, unknown versus absent, open crossing legality, a cheaper detour,
mixed and same-bank combat, shared estimator values, exact mid-crossing remaining
cost, mismatched environments, legacy envelopes and writer-exit/fresh-reader
continuation.

`cargo test -p ech_sim --test river_crossing_v3 -- --ignored --nocapture` requires
the existing V3 package. Its canonical Po witness is `(2,0) <-> (3,0)`, shared side
`e:5206:5824:5207:5825`, class 3. It tests the 12-tick addition and outgoing attack
differential, retains an unresolved northern side as unknown, and compares 32
per-tick authoritative digests after a mid-crossing disk save in fresh processes.
These deterministic source fixtures supplement actual-control play tests; they
do not demonstrate OS input gestures.

The index stores sorted active coordinates and sparse resolved/unknown sides.
Each lookup uses binary searches, `O(log E + log N)` time and no allocation,
full-map scan or source JSON read. Scenario construction does the neighbourhood
scan once. `indexed_payload_bytes()` reports owned vector/string capacity;
allocator bookkeeping and the small struct are excluded. Existing movement work
counters measure route searches and visited nodes. Diagnostic reads never invoke
routing, projection, combat or headquarters solvers.

Run the read-only benchmark after other builds/play probes have stopped:

```powershell
cargo run -p ech_sim --example river_crossing_benchmark -- target/river-crossing-v1/river-measurements-debug.json
```

It records map/rules/index fingerprints, exact indexed payload, index construction
and lookup work, three 600-tick runs for each river-off/on sandbox, route work,
canonical digests, the original friendly roster and one ordinary reachable
crossing route when available. Machine-dependent measurements belong in the
delivery report; they are not deterministic test thresholds. Assets are read
only, with no fallback or regeneration.
