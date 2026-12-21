# Project Echelon · Operational AI V3.1

In **Northern Italy — Free Play**, choose **Human vs AI** and a posture for
the other country. The default sandbox remains manual. Select a friendly
Army or Corps in the OOB or commander shelf to see its force ratio. Open
**Inspect → Operations → Force assessment** to see which Battalions can
fight, how recently the enemy was observed and why a major offensive is
eligible or held. **Compare sectors** and **Locate opportunity** move from
the Army overview to a specific place. Inspecting a report leaves the orders
alone. **Set force posture** applies a choice to that command only.

[![A weak front with a stronger local attack](images/operational-ai-v31/local.png)](images/operational-ai-v31/local.png)

## Try the six paused openings

Open **Scenarios → Developer / Legacy → Gameplay review**. These are
ordinary Free Play games with country commands already issued. All six
start with the player in charge of A and the clock paused. They share
the installed [Northern Italy V3 package](northern-italy-v3-package.md).
The figures below reflect the current review openings. The linked V3.1
captures predate V1.1 sector staging. The weak, local and recovery setups
now give the opposing Division one more row of frontage to keep the
comparison below parity without relying on a displaced rear Battalion.

| Opening and CLI key | Pause | What to check |
| --- | ---: | --- |
| [Understrength defence](images/operational-ai-v31/weak.png) · `weak` | 96 | 84 available against 110 defence gives 0.76×. Preservation holds. [Change posture](images/operational-ai-v31/weak-posture.png) and [check the reason](images/operational-ai-v31/weak-posture-changed.png). |
| [Local advantage](images/operational-ai-v31/local.png) · `local` | 96 | A wider deployment still gives 0.76× overall. Locate a 26 against 10 opportunity at 2.60×. A local advantage alone cannot author a general advance. |
| [Reinforcement and recovery](images/operational-ai-v31/reinforce.png) · `reinforce` | 112 | Compare with the weak opening. A real transfer at tick 96 brings effective attack to 192. Only 108 is available locally. 1.08× still falls short of Preservation. |
| [Major offensive eligibility](images/operational-ai-v31/advantage.png) · `advantage` | 96 | 48 against 30 passes Offensive at 1.60×. The four-cell plan is drawn. Execute it or retain control and wait. |
| [Estimates change on contact](images/operational-ai-v31/contact.png) · `contact` | 8 | Advance to [tick 21](images/operational-ai-v31/contact-changed.png). Enemy defence rises from 30 to 50 as formations arrive. Watch the age reset. |
| [Held command reserve](images/operational-ai-v31/reserve.png) · `reserve` | 16 | Review reserve commands. The [held Corps](images/operational-ai-v31/reserve-corps.png) has 144 attack and contributes zero local attack. Both Corps retain their defensive sectors. |

To launch one directly, choose a key from the table in a fresh PowerShell
session at the repository root.

```powershell
$env:ECH_FRONTAGE_REVIEW='local'
cargo run -p ech_app --locked -- --scenario=free-play --faction=A
```

## Reading the numbers

**Force ratio** divides available local attack by the upper estimate of
deployed enemy defence. Values are rounded for display. Decisions compare
integers before rounding. This is a planning comparison. A battle can draw
different attackers or defenders and terrain can change the result.

- **Nominal** sums the combat profiles of on-map Battalions in the effective
  command. A physical HQ contributes zero. **Effective** uses the combat
  engine's current values including staffing and applicable supply effects.
  **Ready** uses the existing organisation and readiness rules. Its percentage
  is the ready share of effective defence. Stocks use actual stock and capacity.
- **Committed** covers ready forces with duties, orders or protection.
  It can include a reserve with defensive duties. The reserve order's own
  commitment count tracks releases from reserve duty separately.
  **Available** excludes these and reserves. **Local attack** also requires
  presence within one hex of a friendly primary edge. A pending handoff,
  another operation, manual orders, an excluded attachment or a separate
  pocket can make nearby power unavailable. Participant snapshots remain binding.
- **Reserve** includes held and deployed reserve power. Usable reserve
  is a subset. A committed reserve can support its current operation when
  ready and present. Adding reserve power to effective power would count it
  twice. Independent commands outside the current Army stay outside its total.
- **Opportunity** compares attackers with one observed, adjacent defended
  cell. The shared local attack estimator applies the actual axis and crossing
  rules here. The sector total has no assumed crossing or new terrain factor.
  A possible donor on coverage duty requires the existing coverage safety
  check. The opportunity is a location to inspect, with no authority to move.
- **Eligible** describes the force test at the last observation. A national
  order also needs an admissible objective, supply access and a successful
  review of each responsible Corps. Player orders use the normal validators.

## Observation boundary

The friendly roster follows effective operational links, including runtime
commands and loans. For a delegated Army, only the proven open primary
and matching child scopes can establish complete coverage. Sample enemy
contact cells and their immediate neighbours through the occupancy index.
Assign an overlapping cell to its nearest opposing edge, breaking ties in
stable scope order. The Army counts its occupants once. Separately opened
Corps reports can overlap and should never be summed.

The faction-aware estimator supplies local defender counts and defence.
Enemy orders, production, private reserves and attack potential are outside
the report. The current sandbox has exact local evidence. A complete sample
therefore has equal lower and upper bounds. Partial evidence has no upper
bound. Missing evidence gives **unknown**. A complete zero gives **no
contact** and no numeric ratio. An observed empty corridor still needs own
power, coverage, supply and a legal objective. Incomplete evidence blocks
autonomous admission. Reports show their age in ticks and become stale at 48.

`observe_local_enemy_strength` is the adapter for future reconnaissance and
visibility. `enemy_observation` converts samples to bounds and provenance.
A future staff, skill or bias policy could transform those bounds there,
with deterministic inputs and a versioned rule. Any new belief or observation
history that influences later decisions must enter the save and replay
contract first. V3.1 adds no visibility simulation or random rolls.

## Admission and recovery

| Posture | Attack / defence | Ready | Stock | Coverage |
| --- | ---: | ---: | ---: | ---: |
| Preservation | 1.80× | 85% | 80% | 115% |
| Defensive | 1.60× | 80% | 75% | 105% |
| Balanced | 1.35× | 70% | 65% | 100% |
| Offensive | 1.15× | 60% | 55% | 90% |

These are initial gameplay settings in `state/opponent/doctrine.rs`.
Balanced asks for an advantage with enough power to meet the current line
requirement. Preservation also asks for a coverage margin. Offensive can
accept a thin line. All four require resolved frontage without critical gaps.
Coverage is present plus incoming power divided by required power.
The 1.08× reinforcement review illustrates why an extra Division can
improve the situation while the chosen posture still recommends waiting.
These examples exercise decisions. They do not establish competitive balance.

New national policy 4 keeps the V3 command structure, admissions and
one-submission limit. It checks each responsible Corps at plan creation,
launch and resumption. It also compares aggregate available attack to
resistance along the outstanding, legal objective corridors, counting
each sampled cell once. The objective search is limited to eight rows and
depth five. Parent exclusions, unresolved frontage, handoffs and overrides
still apply. In supply games at least 75% of the checked nearby ready power
must have connected, unexhausted access. The access check caps deployment
at 64 candidates and 128 primary edges. Unsupported scopes defer.

A live operation can count its deployed, ready participants. Retention
lowers the attack threshold by 0.25×, the readiness requirement by 15
percentage points and stock and coverage by 20 points each. The access
floor drops to 50%. Reviews normally run eight ticks apart. A failed
admission postpones attack for 24 ticks. Ordinary pressure gets a 32-tick
commitment window. Serious depletion can still trigger a safe pause.
Recovery waits at least 48 ticks after suspension and verifies the same
owner and revisions before resuming. Live combat and failed-contact rules
continue to protect the current operation.

While holding, a critical penetration or gap can justify committing an
eligible local reserve. A separate command can take a bounded containment
mission even before an offensive exists. These use the same country
submission slot as other national orders. Local opportunities guide
inspection and existing bounded execution. V3.1 grants no general
permission to launch opportunistic attacks from a weak line. All
reinforcement draws on existing units and ordinary finite pools.

**Manual** gives advice and leaves execution to the player. Until an
explicit local posture is chosen, Balanced is a preview and older commander
rules stay in effect. **Assisted** offers decisions for approval and checks
the current position again at approval. Changing posture invalidates an old
proposal. **Delegated** needs the relevant permissions and can resume only
a suspension it owns. Neither setting grants national control. Paused
takeover removes the national grant and its posture. See the
[save extension](save-load-v1.md#force-posture-extension).

## Work limits

The UI reads a disposable report. Current policy decisions observe the
authoritative position at review time. They never consume display history.
Effective membership revisions invalidate the cache. Formation, frontline
and watched-cell changes can promote an observation after four ticks.
The ordinary interval is at least 24 ticks, scaled to the number of
commands and staggered by stable ID. Four publications can run per tick.
A report limits traversal to 2,048 roster nodes, 16 sectors and 128 edges
per sector. It retains up to eight opportunities and checks at most four
possible coverage donors per sector. Large bursts of work can delay a
publication. A new command may briefly show unknown.

The assessment layer needs membership, occupancy, current frontage and
combat values. It neither plans routes nor assumes a particular future
formation or rail movement model. See [acceptance and native controls](operational-ai-v31-acceptance.md)
and [paired performance and replay measurements](operational-ai-v31-verification.md).
