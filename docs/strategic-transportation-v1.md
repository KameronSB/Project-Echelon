# Project Echelon · Strategic Transportation V1

## Send a formation by rail

Start a new **Northern Italy — Free Play** session. The gold stations belong
to an [authored training network](railway-fixture-v1.md). Older saves and
other maps open with their original infrastructure.

1. Select a Battalion, an HQ, a stack subset or a command. **Parent** promotes
   a unit to its command. A formation order addresses the effective roster
   including its physical HQs. The number shown at a local zoom badge is
   only the part present there.
2. Choose **Rail**. Hover over a gold station to check occupied platforms.
   Light track is open to the selected side, red is closed. Right-click
   friendly ground near the other end of a line. The destination can be
   away from a station. Try South Fields at (−4, 8) as A or North Fields
   at (4, −8) as B.
3. Check the receipt for accepted and excluded units. Cyan shows the assigned
   track. The card groups the selection by phase and shows the first route,
   its limiting capacity and an estimate before future delays. Each member
   marches to its station. Resume the clock to see boarding, travel, unloading
   and local reassembly. A busy station can take several waves.
4. For another destination, right-click again with **Rail** selected.
   **Stop rail** cancels a ground departure immediately. An occupied train
   must still reach a safe unloading place. Click **Rail** again to return
   to ordinary march and attack. After arrival, units hold until another
   accepted manual order or **Resume plan**. This order draws no front.

In gameplay reviews choose **Send the 1st Division by rail** or **Cancel a
railway departure**, then **Guided play**. Both use ordinary Free Play
authority and the actual selection and toolbar controls. **Find** points
out the relevant control or destination. The guide never issues an order.

| Report | What to do |
| --- | --- |
| No station or no route | Check both ends for friendly access. March closer to another gold station or choose another corridor. |
| Waiting for assembly, a platform or track | Let the queue advance. Send a smaller group or redirect some passengers. |
| Ground blocked | Clear space at the station or move other units away from the destination. |
| Line interrupted | Restore control, redirect at a reachable node or request a safe stop. Captured track may leave passengers waiting. |
| Engaged | Resolve or lawfully leave combat before ordering a departure. |

## Simulation contract

`RailRedeploy` and `CancelRailRedeployment` carry stable Unit IDs. Free Play
checks the human controller and every recipient's country before dispatch.
The simulation deduplicates and sorts the submitted snapshot. A valid
member takes a player hold only after route admission. An excluded member
keeps its previous order. Automatic assignments do not expand a journey.
Operational parents, including attachments and temporary loans, keep
their normal expiry rules. A loan can end on the way.

An itinerary is shared by matching station pairs. Passengers under the
same effective subordinate and itinerary share a batch. A physical HQ
belongs to its own command. There is no train entity, new formation or
invented stock. Each ticket has one deadline and can lease one platform
or one undirected segment. Events are ordered by tick and Unit ID.
Processing fits up to 192 new assembly starts into one tick across
orders. Cancelled slots can be reused. A blocked event retries after
four ticks. Loading and unloading each take two ticks.

Loading units still occupy ground and may have to defend. Engagement
cancels pending ground work. Departure removes the passenger from
occupancy, local contact, combat eligibility, ground recovery and supply
delivery. Its last ground coordinate remains historical. The same unit
retains its officers, personnel, strength, organisation, supply stock,
operational identity and manual hold. Aboard units cannot march, attack
or resume automation. A redirection starts after the committed segment.
Cancellation requests the first safe station on the retained route. A
cut segment normally retains the lease. Cancellation can unload at the
last confirmed station if still friendly and safe. At a junction with
no safe stop the train waits. Unloading checks access and actual stack
space again at completion. A failed attempt leaves passengers aboard.

Ground legs use friendly routes, with a 512-tick search horizon and a
control check before entry. An axial shortcut requires the unique
shortest line and every edge at its minimum legal cost. Final deployment
looks within seven hexes of the click, prefers free space, reserves room
at stations and tries up to four candidate routes per event. It never
claims enemy ground. The estimate uses remaining events and ground
travel assumptions. Queueing, obstruction and changes of control can
extend the journey indefinitely.

## Work and persistence

The graph indexes coordinates, station buckets and adjacent edges.
Free Play uses the V3 macro centres and actual loaded map footprint.
A custom fixture uses point buckets. A clear approach to the nearest
terminals permits reuse of a station-pair search. Equal distances favor
alignment with the journey, then stable identity. The fallback considers
up to eight reachable stations within twelve steps at each end. A
multi-source shortest-path search weights a local approach step at
eight ticks. It settles at most 512 nodes and retains up to 128 edges.
A bounded cache of 256 queries expires on graph, control, occupancy
or combat changes. These bounds can refuse longer or more circuitous
journeys. They do not guarantee a globally fastest combination of
walking and riding.

The event index, search cache, work counters, selection and meshes do
not participate in decisions across a reload. [Save V16](save-load-v1.md)
retains the graph, ticket state and shared route records. The simulation
reconstructs indexes from those records. Display updates use retained
orders. Station hover and camera movement do no route search. The five
batched mesh layers are shared across zoom levels. Boarding or returning
updates occupancy partitions and any remote fractions for split commands.
A membership, map or visibility change still requires a full refresh.

## Limits and V2 extension points

- The network is a gameplay fixture. A future importer can provide a
  separately versioned definition with its own provenance and save binding.
- Capacity counts physical units. A future policy could assign different
  transport costs by role and add timetable priorities to the current
  reservation index. There is no train economy or construction.
- Closures are explicit host events or consequences of ground control.
  V1 waits or accepts a player diversion. It does not continuously search
  for detours. The national opponent receives no new railway policy.
- The rail order ends in a hold. Additional onward orders are issued
  after arrival. A future explicit itinerary queue could use the same
  admission and ownership checks.

[Acceptance tests, measurements and screenshots](strategic-transportation-v1-verification.md)
