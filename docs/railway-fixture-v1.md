# Project Echelon railway fixture V1

The [Free Play sidecar](../assets/scenarios/italy-rail-v1.json) is an authored
gameplay fixture. Its station names, alignments, capacities and journey times
are invented. It makes no claim to historical or modern railway accuracy.
The existing terrain, river and supply packages remain independent.

## Source audit

The two local ECHMAP02 binaries each have a 264-byte header and 2,230
168-byte cell records. Counting the rail byte at zero-based offset 157 in
each record gave the following results.

| Package | Class 0 | Class 1 | Class 2 |
| --- | ---: | ---: | ---: |
| Checked-in Northern Italy V2 | 1,424 | 44 | 762 |
| Installed Northern Italy V3 | 2,230 | 0 | 0 |

The [V2 metadata](../assets/scenarios/northern_italy/northern_italy_metadata.json)
identifies modern OpenStreetMap contributions via Geofabrik. It describes
the rail values as cell summaries inherited from the original CSV by global
ID. The three PBF inputs for Italy, Switzerland and Rhône-Alpes referenced
under `E:\NorthernItaly\data\osm` were present outside the repository during
the audit. The summaries lack station identities, connectivity and access
rules. Reconstructing a network from those raw extracts would require a
separate import and validation pass. No PBF content was copied or processed.

The [registered V3 package](northern-italy-v3-package.md) lists 76 entries in
`candidate-sources.json` under `source_files`. They cover land cover,
elevation, population, built surface, settlements, shoreline, rivers and
country masks. None supplies a railway graph. All 2,230 V3 microhex CSV rows
also have `rail_class=0`. The optional V1 definition adds no fields to either
existing package.

## Playing the fixture

| Country | Embark | Destination | Alternative line |
| --- | --- | --- | --- |
| A | South Central (−4, 0) | South Fields (−4, 8) | Mill Junction (−8, 4) |
| B | North Central (4, 0) | North Fields (4, −8) | Lake Junction (8, −4) |

The full theatre has 39 stations, two junction-only nodes and 52 bidirectional
segments. A station has three platform slots. Each segment has one to three
shared slots. Segment 200 crosses the initial boundary. It becomes usable
only when one faction has friendly, traversable, uncontested access to its
entire footprint. Occupied friendly ground can support through traffic.
Unloading still needs a physical place for each passenger.

Each node row gives its positive stable ID, local q, local r and display name.
Each segment row gives its ID, endpoint IDs and capacity. V1 expands these
straight alignments into exact adjacent microhex steps using integer line
interpolation. A step costs two ticks and represents approximately 5,196 m
between centres. Both routes above take 16 rail ticks before handling,
congestion or walking. A new edition can add explicit curved alignments or
different segment speeds behind its own version and validation.

The fixture lists the 16 V3 macro centres in the same order as
`macro_membership.json`. Converting a source centre to local axial coordinates
gives `(center_r - 1939, 3574 - center_q - center_r)`. The index includes only
stations on present traversable cells within radius eight of their parent.
The opt-in V3 test checks these against the actual imported cell memberships.
The radius-ten synthetic test map keeps only complete tracks that fit.

At order time the planner first checks nearby stations and a direct friendly
approach. Dispersed units can reuse a cached station pair. If necessary a
local flood considers up to eight reachable platforms within 12 steps at each
end. An exact available station pins that endpoint. The fallback search adds
eight units of cost per walking step to rail ticks, with stable ID tie breaks.
A search settles at most 512 nodes and returns at most 128 edges. At most 256
results are cached against infrastructure, control, occupancy and combat
revisions. Cache entries and work counters are disposable. Restoring a save
rechecks topology and reconstructs indexes without routing or moving units.

Run `cargo test -p ech_sim railway` for synthetic checks. With the V3 package
installed, run `cargo test -p ech_sim railway_v3_membership_and_footprint -- --ignored`.
