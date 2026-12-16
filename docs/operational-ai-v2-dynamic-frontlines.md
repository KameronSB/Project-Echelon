# Project Echelon · Operational AI V2

[Player checklist](operational-ai-v2-player-checklist.md) · [Verification and native evidence](operational-ai-v2-verification.md)

## The Milan split

Country A now keeps fighting along its surviving main line. Select **A Army 1 → Inspect → Operations**. The two Corps rows show where the attack still has authority. A separate amber loop marks the pocket. **No separate Corps assigned** means no one has permission to take that loop over as another Army attack.

![A Army 1 showing the first pocket, its two Corps and live participation](images/operational-ai-v2/pocket.png)

In fresh Northern Italy Free Play, Country A created an Army from the first two Divisions, Brigade and Regiment. The third Division remained independent. The 16 connected edges at q = 0, r = −6 through 1 run northeast and east at each position. The four-cell objective runs from (10,−6) to Milan (10,−3). Aggressive posture, 10% reserve, Execute, then Pause and Resume at tick 4 admit 13 and 12 distinct Battalions. Country B receives no orders in this comparison.

| Moment | Observation |
| --- | --- |
| 25 and 26 | Control changes, then the changed frontline is published. |
| 49, 92 and 95 | Combat opens through ordinary contact. The first defenders retreat. |
| 101 | A capture leaves a projection pending. The Army cannot use the old map drawing as authority. |
| 102 | Army 20049, source and plan 1, generation 14. Primary 1 stays open with 25 edges. Closed component 2 descends from 1 and surrounds B territory (1,−3) and (2,−3) with ten edges. |
| [V1](images/operational-ai-v2/before-112.png) | Requiring exactly one component in scope synchronisation, child projection and audit emptied both current scopes. Child sources 2 and 3 reported `SourceUnresolved(NoConnectedBoundaryPath)`. Two fights ended with `AttackersCancelled` despite the surviving open path. |
| [V2](images/operational-ai-v2/after-112.png) | Corps 20050 and 20051 keep their own sources, objectives and admitted rosters. At the split they cover nine and sixteen edges. Fifteen Battalions are moving, three are engaged and seventeen orders remain. The two fights continue to defender retreats. |
| [192](images/operational-ai-v2/continued.png) | Two separate pockets coexist with the current primary. The advance still has to find legal approaches. |
| [384](images/operational-ai-v2/after-384.png) | One of four objective cells is held. Two capacity blocks and a retained failed contact at (7,−5) remain. The Army has stalled. The Milan objective is incomplete. |

The new regression first failed on the old implementation with `MultiComponent` where an exact primary partition was expected. The changed test still requires edge-for-edge equality, stable commands, no roster duplication and no unauthorised destinations.

## Which responsibilities can continue

1. The simulation commits exact ordered shared edges, lineage, cycle seams and endpoint witnesses. Only a resolved, nonempty, open primary whose original contact remains open can supply Corps attack sectors. Every other component must be closed or have both verified boundary anchors. A boundary witness never draws or authorises an extra contact. Multiple components require successful topology validation.
2. Split the primary at whole friendly positions. Keep previous seams wherever possible, retaining Corps order and original sources. Synchronise once per committed generation and invalidate changed children. A newly excluded secondary can still require withdrawal of an automatic action on a child whose own edges stayed identical.
3. If there are fewer position groups than commands, a partial partition needs exact previous ownership for every surviving edge, one owner per group and monotone command order. A missing, mixed or reversed group fails closed. Unrepresented children get no scope. The last full partition remains a reference for repair. The Army audit cannot claim complete responsibility for a missing child.
4. Each executing child must still have exactly one supported open span. Exclude the parent's secondary contacts from ordinary offensive targeting and exploitation. Release affected automatic intent and its combat participation through the existing ownership paths. Retain manual queues, explicit reduction authority, protected reserves, prior failed contacts, original breaches and depth history. A full-line fallback, restructure or broad sector rebalance cannot silently surrender a pocket.
5. Pending, unresolved, retired and historical shapes supply no fresh attack permission. An unanchored second open span needs separate orders. In the boundary regression ordinary movement creates that span next to a valid pocket. Both Corps suspend, their attacks stay stopped and the prior scopes remain available for recovery.

A closed boundary proves a territorial cut only when all inward faces agree and every contact still has the correct opposing control. Exact signed vertex area and edge orientation identify the inner side. Every adjacency leaving that interior crosses the ring. This distinguishes a friendly pocket from an enemy pocket without estimating supply isolation or assuming there is a garrison. Mixed or uncertain ownership stays unclassified.

Ordinary non-Army lines can keep their existing eligible defensive cohorts. A delegated Army has no spare Battalion controller. It publishes the unstaffed containment demand explicitly. A player can order an independent formation to act, as in **relief**, or leave it alone. In **reduction**, ordinary A captures retire the first pocket at tick 175. In **rejoin**, eight eligible B Battalions receive an advance to (3,−3), leaving the engaged ninth alone. B retakes that cell at 196. At 197 the original pocket merges into the primary. The later six-edge pocket survives. No fixture writes positions, casualties, combat results, ownership or objective completion.

## How decisions change

**Continuation is automatic for an existing execution.** The normal Corps planner continues to compare local combat power, readiness, organisation, friendly approach, support, rear connection, route capacity, supply, distance and reserve eligibility. Existing input watches and local reorganisation timers control its retries. A changed topology is neither a new operation nor permission to clear a failed assault. Pause and Resume preserve the execution. Stop releases it. Culmination and recovery use their own rules. Completion alone never orders a human Army onward.

**The national controller is optional.** In new Human vs AI games policy 2 surveys up to 13 columns and nine centres for five connected positions. It prefers nearby eligible members of its own Army before centre distance. The first objective survey uses at most eight rows, three depths and five steps per row. Longer or unclear searches can end in a hold. The opposition estimate uses the faction-aware local combat estimator. Enemy plans, production, reserves and supply are private. Fog of war remains future work.

On completion the controller verifies possession, no unresolved battle or failed contact and a 32-tick regroup interval. It may then retain one completed Corps objective exactly and bend the other part of the line forward. Only a straight two-Corps objective with the right live owners and scopes can use this option. Up to three depths per wing compete on known concentration, spare power, depth, resistance and stable identity. The lead needs at least two-thirds ready power, half stock, spare power after coverage and reserve commitments, an intact rear and no critical gap or protected order. A broader follow-up requires both wings and forward progress beyond the previous leading column. There is no lateral transfer of Battalions.

Revision, posture, reserve policy and launch cross ordinary admission separately. Current command ownership, handoffs, child plans and the secured wing are checked again. A lost objective can force defence. Only the outstanding wing counts when measuring a lone lead's exhaustion. Local reorganisation and a national suspension have distinct owners. Only an unchanged national pause can be resumed by that controller after the recovery window. A rejected national order cannot repeat every tick. Normal reviews are eight ticks apart, containment backs off and a change on the owned line can bring the next review forward. At most one country command is submitted per tick.

**Defence is automatic on assigned lines.** An enemy concentration at distance two needs two known defenders behind a traversable hostile approach. The estimate can justify a precaution from the same component. It cannot on its own authorise a critical response, counterattack or withdrawal. A serious warning without a response remains visible. Actual losses and broken continuity outrank forecasts of the same severity. Threat order then uses power shortfall and exact coordinate ties. Existing coverage, flank, rear-link and depletion evidence, active missions, manual orders, fallback permissions and cumulative donor coverage remain in force. Local quiet time is 12 ticks and recent losses persist for 48. Four candidates and a 32-tick local route horizon bound response work.

Timed encounters keep their contact-only warning policy and original response budget. Free Play uses the adaptive policy in both Manual and Human vs AI games.

## Presentation and persistence

**Operations** reads retained evidence. [V2.1](operational-ai-v2.1-stabilisation.md) pages through secondary components and Corps in groups of three. The generation, selected owner and delegation revision must still match. The full component geometry supplies the joins for both highlight and selection. The parent shelf stays visible. **AI** shows admitted roles, held frontage, local priority, reinforcement demand, reserves, remaining objective, last order and review deadline. **F3 → Work / AI** holds the most recent 24 country transitions. Historical decisions keep their own objectives and reasons. Live counts describe the current commands.

Manual saves and takeover use envelope 10. Active AI uses 11 with an explicit controller policy version. New action and threat variants are appended. A V1 controller keeps the old survey and decision path when restored. Shared simulation corrections apply to all games. Old saves do not gain a new national controller. Role labels, highlight state, frame timings and the recent display-only progress window have no vote in simulation. No dependencies, networking, map rebuild, scenario IDs or asset changes are required.

## Limits and next steps

The AI still works in a local valley corridor and has no theatre-wide objective search. It may exhaust its options or remain blocked. A disconnected front needs its own command, and a secondary Army pocket has no autonomous reduction force. The approach detector observes concentration and cannot infer intention. Local responses do not optimise every simultaneous gap. A wider version would need explicit independent containment grants, validated transfer of separate front segments, a broader observation model and measured multi-sector scheduling. The [verification report](operational-ai-v2-verification.md) records the extra cost of running the surviving operations.
