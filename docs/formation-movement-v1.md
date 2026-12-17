# Formation Movement V1

A Division march in Project Echelon is an order to assemble around one physical HQ. Each Battalion and subordinate HQ moves from its own position. The formation keeps its identity and reporting relationships.

## Play a march

1. Start **Northern Italy — Free Play**. Leave the clock paused while choosing orders. In **Tactical**, single-click an HQ to inspect just that counter. Double-click the Division HQ to select its whole command. On a busy hex, use the stack list or select the Division in **OOB**. Selection itself never moves a unit.
2. With one Division selected, choose **Relocate**, then **Plan Division march**. Left-click the friendly microhex where you want the HQ. The six compass buttons change the facing of the regimental layout. The default is east.
3. Check the cross and arrow at the HQ anchor. The dashed paths lead toward the rings for individual destinations. Larger rings indicate regimental areas. **Next page** shows individuals, current duties and destinations. Members who will stay behind appear first when any are excluded.
4. Choose **Confirm move** to send the reviewed order. The simulation checks the current roster, duties, routes and destinations again. If something consequential changed, click the destination or a facing again and review the new proposal. **Cancel preview** and Escape discard a draft without issuing orders.
5. **Resume** to march. Open **Relocate** again to check arrival counts or find an interrupted member. An HQ can arrive before its troops. A partial arrival means the admitted members have assembled and other members stayed out of the march.
6. **Cancel move** releases the current march or its completed hold. It stops only the remaining owned work at the current occupied cells. Existing automation may then resume. For a new assembly, release the old hold and review another destination. A later accepted individual order takes just that member. A rejected one leaves the old order in place.

![Division review with facing, regimental areas and individual routes](images/formation-movement-v1/march.png)

### When the plan is incomplete

- An active battle, a direct queue, another movement lease, a reserve assignment, an offensive, a defended sector or a containment duty can protect a member. Review the reason in the member list. No player order is needed to leave those protected units alone.
- A missing or protected source HQ, a full HQ cell, an unreachable approach or no eligible Battalion can prevent admission. Move the anchor into a clear friendly area. For an outlying group, rotating the layout may be enough.
- A cell can fill or change hands after confirmation. Ordinary movement supplies the live reason. A route is a plan, never an entitlement to future capacity. A unit cannot enter enemy territory on this order. Use the tactical or offensive controls for combat.
- A transfer that overlaps a live march or its held positions requires an explicit release. If an effective assignment expires and changes the reviewed membership, the old march releases its surviving orders. Review the new roster before regrouping. New arrivals do not inherit a route automatically.
- The saved game retains progress, interruptions, exclusion reasons and arrival holds. An unconfirmed draft, camera position, member page and current selection are local. After loading, select the Division and open **Relocate**.

![A protected Battalion remains on its independent order](images/formation-movement-v1/march-duty.png)

## Playable openings

Choose **Developer / Legacy → Gameplay review → Division movement**. These are paused, ordinary Country A Free Play sessions on the installed Northern Italy V3 map. To open one directly, set `ECH_FRONTAGE_REVIEW` to its key with the national opponent off.

```powershell
$env:ECH_V3_ASSET_DIR = (Resolve-Path 'map-generation/output/northern-italy-v3').Path
$env:ECH_FRONTAGE_REVIEW = 'march-duty'
cargo run --offline --locked -p ech_app -- --scenario=free-play --faction=A
Remove-Item Env:ECH_FRONTAGE_REVIEW
```

| Key | Tick | What to try |
|---|---:|---|
| `march` | 0 | Review all three Regiments of the 1st Division. Turn the facing and confirm. |
| `march-terrain` | 0 | Inspect the longer mountain approach toward the coast near Genoa. |
| `march-full` | 96 | Four units have filled the requested HQ hex. Choose a nearby friendly cell. |
| `march-duty` | 0 | A-01 has its own destination. Confirm the other eight Battalions and HQ. |
| `march-split` | 90 | Four members have arrived and six are still moving. Resume until the hold. |
| `march-partial` | 192 | All nine admitted members have arrived. One Battalion was excluded. |
| `march-override` | 12 | A direct Battalion order interrupted its participation. Check the other members, then cancel the parent. |
| `march-transfer` | 12 | The old march was explicitly released before transfer to a newly formed Corps. Inspect the new hierarchy and the fresh draft. |
| `march-load` | 12 | The active parent has passed through the normal save encoder, decoder and environment restore in memory. Continue it or make a disk save. |
| `march-two` | 12 | The 1st and 2nd Divisions are travelling independently. Select the other command to inspect or cancel only its plan. |
| `march-hq` | 24 | A runtime Army and its Corps have a distant defensive front. Follow the physical HQs as the command deploys. |

### Army and Corps headquarters

Use **Create Corps** or **Form Army** with eligible formations. Give the new command a defensive frontline and resume. An Army delegates the front to its Corps. The HQ solver uses the committed responsibility and chooses a friendly rear position. An HQ already within acceptable range can stay where it is. A manual movement order takes priority.

| HQ | Preferred depth in microhexes | Accepted depth |
|---|---:|---:|
| Division | 2–4 | 1–6 |
| Corps | 4–8 | 2–12 |
| Army | 6–10 | 3–15 |

The physical counters move independently and can overlap in a stack. Use OOB to find a particular HQ. No extra fighting power comes from raising the HQ. The [acceptance report](formation-movement-v1-acceptance.md) records actual movement for both countries and a separately created Corps.

### Reading the balance bar

![Army and Corps balance bars with the Operations breakdown](images/formation-movement-v1/strength-weak.png)

The left green segment represents available local attack and the right red segment represents the upper estimate of opposing defence. The light centre mark means parity. A 0.93× comparison gives green about 48% of the bar. The exact label remains readable without colour. STR and ORG below the bar still describe readiness. The bar does not predict the chance of winning.

Select the Army or Corps and open **Inspect → Operations** for the estimate range, coverage, age, posture and sector details. No contact, unknown opposition, stale reports and held command reserves have text labels without a bar. No additional observation or AI decision runs to draw the bar.

## Implementation and limits

The Division path uses `GameCommand::MarchFormation` under the ordinary country gate. It takes a full effective membership snapshot and a separate admitted list. Protected rows are retained without a relocation owner. The physical source HQ is mandatory. Organic Regiments and effective attachments determine grouping. The planner accepts up to 64 physical members and 16 groups. The default roster is only one case.

The planner evaluates nearby friendly slots within two microhexes of each group's nominal centre. It considers ordinary route ticks, a 12-tick ranking penalty per hex of dispersion, and local terrain cost as a preference. These scores choose a destination. Actual movement charges the normal directed edge duration including river crossings. Stable formation, unit and coordinate order resolve ties. Incoming orders and occupied cells count against stack capacity.

Compatible movers share a reverse, directed microhex search from the assembly area. It prices each edge in the direction of travel. Multiple members entering through the same gateway reuse local route trees. A newly saturated cell invalidates the local trees. A proposal has an 8,192-node shared search budget, four individual fallback searches of up to 4,096 nodes each and a total budget of 65,536 nodes. A shared path more than 16 steps longer than the straight hex distance goes to bounded fallback. Failure within these limits can leave a reachable member out. A composed route need not be the globally shortest path to its final slot.

The route caches live for one immutable planning pass. Admission starts a fresh pass. The client retains the result across display frames. A disposable OOB and operational revision stamp avoids repeating unchanged membership checks. Fixed ticks follow the active movement and ownership indexes. There is no periodic global path search. One explicit planning pass still examines the active order index once for inbound capacity. The [paired benchmark](formation-movement-v1-verification.md) quantifies that remaining cost.

No macro routing layer was added. The shared microhex approach already reduced visited nodes substantially at every measured scale. Adding a second graph would require validating directional crossing costs, partial map parents and dynamic capacity at the microhex boundary. The measurements establish no additional benefit for that complexity. A future long-distance planner can supply a corridor while retaining the current microhex admission and execution boundary. There is no rail movement, speed bonus or whole-formation teleport.

For Brigade and Regiment orders see [Formation Relocation and Deployment V1](formation-relocation-v1.md). For retained intelligence see [Operational AI V3.1](operational-ai-v31-acceptance.md).
