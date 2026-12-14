# Operational Command Intelligence V1

Project Echelon · Northern Italy — Free Play · 12 December 2026

Select one friendly command, open **Inspect → Commander intelligence** and choose how much authority to give it. Every formation starts in **Manual**. A selection or a change of country never transfers a controller. Pausing the clock freezes scheduled decisions. Policy changes and reviews still pass through normal command admission while paused.

| Mode | What happens |
| --- | --- |
| Manual | The player directs operations. Existing deployment, defensive responses, reserve rules, movement queues and offensive execution continue. |
| Assisted | The commander assesses the assigned duty. **Approve** rechecks the displayed proposal and authorises one action. **Dismiss** declines it. A fallback suggestion is advice only. |
| Delegated | Only enabled permissions apply. **Manage assigned operations** plus **Suspend** permits suspension. **Resume** also requires management and a verified commander-owned pause. **Use reserves** and **Request aid** are separate grants. |

A superior's settings apply to its own operations. They grant no permissions to subordinate controllers. An Army can manage an Army order through its original Corps delegates. An inherited sector gives its observer no execution rights over a superior's plan. Switching to Manual stops the controller, withdraws its outstanding requests and gives up its automatic resume authority. Existing pauses, operations and committed reserves remain in effect. Permission choices are retained for the next explicit mode change.

## Try it in Free Play

The [V3 package](northern-italy-v3-package.md) must be installed. These commands create an isolated profile for the demonstration. They leave the ordinary Free Play setup and Defence of Piacenza unchanged.

```powershell
Set-Location E:\Project-Echelon
$demo = Join-Path $env:TEMP "ech-command-intelligence-demo"
$env:ECH_COMMANDER_DEMO = '1'
try {
    .\tools\launch_echelon.ps1 -Scenario free-play `
        -BuildDirectory "$demo/build" -SaveDirectory "$demo/saves" `
        -PreferenceDirectory "$demo/prefs" -Wait
} finally {
    Remove-Item Env:ECH_COMMANDER_DEMO
}
```

**Objectives / status** identifies the commander demonstration. On fresh launch Country A has two active Division offensives, a Regiment holding eight positions with three Battalions, and an uncommitted four-Battalion Brigade under its Corps. The setup stages ordinary country commands in one transaction at tick zero. No stats, stockpiles, terrain or unit positions are edited. No recommendation or permission is preloaded. A named save retains the ordinary Free Play scenario ID. Loading restores the saved orders.

1. Leave the clock paused. Use **OOB** or the commander shelf to select **A 1st Infantry Division**. In **Inspect**, open **Commander intelligence** and verify Manual. The Operations tab shows the existing attack.
2. Choose **Assisted**. At speed 1, resume the clock briefly and pause after the time advances by 15 game minutes. Each Division has nine manoeuvre Battalions for ten positions. Review **Suspend offensive** and open **Staff assessment** for the power and occupancy figures. The attack is still active. Approve the proposal. The operation pauses. If the planner revised the operation in the meantime, advance one more tick and review the new proposal.
3. Select **A 3rd Infantry Division**. Choose **Delegated**, leave permissions off and advance briefly. Inspect the blocked suspension. Expand **Permissions**, enable **Manage assigned operations** and **Suspend**, and advance again. Check the delegated action and the paused offensive. Small screens have **Up** and **Down** controls and support scrolling.
4. Select **A Independent Regiment** under **A Corps 1**, enable **Delegated → Request aid** and advance. The Regiment reports insufficient cover. The Brigade is still a Corps reserve. Save the game with this request pending, then load it. Inspect the same request ID and the two earlier decisions.
5. Select **A Corps 1** and choose **Assisted**. Advance, pause, and review the reserve request. Approve **Commit A Independent Brigade**. Inspect the request history and the four committed Battalions. They remain under Corps authority. Commitment releases the existing reserve through normal rules. The Regiment gains no new subordinate, and no automatic transfer to its line is promised.
6. Use the Operations controls to resume the first attack yourself and pause it again. Even with **Manage assigned operations** and **Resume** enabled, the commander cannot lift that player pause. Manual movement queues and active engagements also protect the affected duties. Change to Manual to stop new decisions.
7. Switch to Country B via **Country**. Verify that its formation policies are independent. Switch back to check the retained Country A settings. Keep in mind that delegated commands on either side keep running while the simulation advances.
8. For a longer supply check, restart the demonstration. In new Free Play sessions open Supply and use **Remove 1** four times for Country A and again for Country B, then return to Country A. Enable Assisted only on **A 2nd Infantry Division** and leave the opening orders alone. Watch the supply assessment after the first distribution cycle and again as the finite stockpile drains at high speed. The reference run reached 29.2% unit stocks and zero refill at tick 1,844 while access remained connected. The commander identified the shortage without placing an order. Other play changes this timing.

## How a decision is made

The authoritative modules are under `crates/ech_sim/src/state/intelligence`. The Bevy inspector reads the latest retained evidence and sends `SetCommanderPolicy` or `ReviewCommanderDecision` with stable formation and decision identities. A pending click stays bound to what was displayed. The country actor is authenticated separately. A review re-observes and re-scores, checks hierarchy, source generation, plan and child revisions, reserve identities, pending work and protected duties. A stale approval queues a fresh review for the next tick. Approval never silently targets a replacement recommendation.

- **Observation.** Match the command's own faction and current effective parentage. Read cached operational summaries and direct children. Incremental leaf reductions add manoeuvre availability, organisation, manual and combat commitments, and demand-weighted stocks. HQs consume supply separately. Access remains unknown until the first completed distribution cycle observed while enabled. Actual consumption and refill are retained. National replacements are available pools, with no forecast of arrival. Source-local coverage distinguishes assignment, physical holders, inbound units, required and present power. Army coverage is reduced from delegated sectors. No opposing accounts, plans, rosters or hidden strength estimates are queried. Existing coverage classifications can reflect observed contact. This is an initial own-side policy with no new fog-of-war model.
- **Utility.** V1 ranks eligible actions by integer score, then stable action order and target ID. A retained choice gets six points. Examples include sustaining defence at 30, allowing recovery at 70, requesting aid at 75, local reserve use at 88, suspending an undercovered attack at 90 and responding to a subordinate with a reserve at 105. Staff assessment separates score, permission and blockers. Insufficient formation organisation or ready power below half, personnel below three quarters, thin or critical coverage and low supply are separate concerns. Stock below 30% or loss of access for at least half of consumers merits review. Recovery needs at least 75% organisation and ready power, no observed gaps or thin sectors, and at least 65% stock with confirmed access where supply exists.
- **Hard limits.** A plan must have one valid open primary component, a committed source and the expected execution owner. Pending or unresolved projection, multiple components, handoffs, failed contacts and exploitation failures, active combat, manual orders, conflicting duties, local counterattacks, point objectives and mixed-country participants can veto the action. Automatic culmination and reorganisation run first. A commander can resume only a pause it actually obtained, on the same plan and child revisions with unchanged membership. An intervening player execution change revokes the token. Any membership revision conservatively invalidates an old approval or pause token, even elsewhere in the hierarchy.
- **Admission.** Only `SetOffensiveExecution` for Pause or Resume and `CommitReserveFormation` can change operations. Both go back through ordinary country or faction validation. The Army transaction continues to own delegation. An Army reserve that would implicitly start a child objective is withheld. There is no automatic drafting, withdrawal, release, personnel conversion, recruitment, transfer or new formation creation.
- **Requests.** Each commander can report to one current eligible superior in the same country. The receiver checks the highest priority, oldest ID first. Forwarding requires a second decision and links the two records. Unavailable support can remain blocked until reviewed or expired. Withdrawal, relief, rejection and commitment close the related chain. A pure supply concern requests review and cannot mobilise a reserve. Expiry is 192 ticks, with 16 due expirations serviced per tick. The last 128 closed records are retained globally. One sustained shortage can prompt one local mobilisation and one report. A new source, new superior or observed relief lasting at least 48 ticks resets this protection.

## Work and persistence

The fixed-tick stage runs after handoffs and operational summary reduction. A sorted set of absolute tick and formation ID contains at most one entry per controller. Due work retains its original age across a budget boundary. A tick processes at most 16 scheduled commander assessments and two autonomous submissions. The controller budget bounds decisions, not individual frontage windows or transaction cost. A proposal requiring a report can also recheck the requesting command. Explicit human reviews run at the normal command boundary.

Base intervals are 16 ticks for Army, 24 for Corps and 48 for lower commands. The scheduler uses the greater of the base interval and the number of enabled commands divided by 12, rounded up, plus formation ID modulo seven. This leaves capacity for events. Source, hierarchy, readiness, access and protected-duty changes can bring a review forward. Routine wakeups respect a four-tick minimum. A 48-tick commitment and separate entry and recovery thresholds limit reversals. Rejection and dismissal impose 64 ticks of backoff. A refused target with identical duty and revision remains blocked. The simulation uses no wall clock, camera information or UI polling to make these choices.

Fresh Free Play games include this same authority in [v10](save-load-v1.md#national-production-extension). The optional v9 save envelope includes policy V1, controllers and country identities, observation inputs, action and pause evidence, duplicate suppression, retry timers, request indexes and the full due queue. Previous v1–8 envelopes restore Manual, and unconfigured sessions retain their original encoding. Diagnostics and their timing counters are disposable. Save restoration checks controller ownership, schedule correspondence, request links, retained observation bounds and versions. A passive inspector or diagnostic read runs no planner, pathfinding or projection.

## Physical acceptance

- Use a physical mouse at 1280×720 and 1920×1080 with default and larger text. Confirm that standard tabs, scrolling, permissions, approval and dismissal are reachable without clicking through to the map.
- Advance and pause during a review. Confirm that a stale click is rejected and the replacement recommendation is separately reviewable.
- Test manual intervention, country switching, a pending-request save and the Corps response using the steps above. Confirm that the same units and HQs remain in the hierarchy.

## Extension boundary

For **Autonomous Opponent and Free Play V1**, add a country-level owner that chooses which commands to enable and which existing proposals to review. Reuse the same observation boundary, actor checks, scheduling and command dispatcher. Keep the scripted Piacenza opponent isolated until explicitly replaced. Future visibility models can narrow the observation adapter. Larger active-front workloads should measure coverage reads, national context and transaction costs before increasing concurrency. No network, strategic planner or officer personality model is present.

## Headless measurements

Windows, AMD Ryzen 9 5900X, Rust 1.98.0, locked release build. Each workload starts from the same fixture for three repeats. Times below are medians of three per-run totals or percentiles. All samples of each workload and mode produced the same authority digest. Final Manual digests matched the equivalent `63b5fd6` runs for every workload. Configuration, construction, hashing, diagnostic polling and save encoding are outside the tick timers. Measurements include the simulation's existing systems, exclude Bevy and do not predict frame rate.

The first row is the 78-unit Free Play roster after 160 ticks. The attack starts immediately with a real 25-Battalion Army delegated to two Corps, 81 physical units in total. Each synthetic hierarchy has nine Battalions and an HQ per Division, three logical Regiments per Division, two sides and no active front. For the Assisted column all eligible commands on both sides use Assisted. The synthetic rows cover 384 settled ticks after 160 warm-up ticks. V1 schedules routine work even in quiet periods, so the very small idle baseline is important.

| Workload | Before ms | Manual ms | Assisted ms | p95 µs before / Manual / Assisted | Controllers | Decisions | Candidates | Summary reads | Earlier reviews | Peak / final due |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Free Play | 1.840 | 1.787 | 3.624 | 18.0 / 17.4 / 36.0 | 10 | 76 | 76 | 244 | 0 | 4 / 0 |
| Army attack | 171.794 | 169.536 | 183.840 | 1417.2 / 1395.0 / 1552.9 | 13 | 268 | 332 | 822 | 172 | 13 / 0 |
| 1,000 | 0.124 | 0.118 | 1.056 | 0.4 / 0.4 / 5.7 | 100 | 753 | 753 | 3012 | 0 | 6 / 0 |
| 5,000 | 0.128 | 0.121 | 4.454 | 0.4 / 0.4 / 18.1 | 500 | 3815 | 3815 | 15260 | 0 | 22 / 0 |
| 10,000 | 0.124 | 0.119 | 5.290 | 0.4 / 0.4 / 20.0 | 1000 | 4346 | 4346 | 17384 | 0 | 22 / 2 |
| 20,000 | 0.124 | 0.120 | 5.530 | 0.4 / 0.4 / 20.3 | 2000 | 4544 | 4544 | 18176 | 0 | 16 / 0 |

Each timing column covers 384 ticks except the p95 column, which describes individual ticks. The decisions column counts scheduled assessments, including decisions to retain the current action. Summary reads count own and direct-child operational summaries. Earlier reviews count successful reschedules, so one command can contribute several events. Peak due includes work serviced immediately. The Assisted measurements submitted zero commands. Manual has zero intelligence work.

At 20,000 units the first wave peaked at 2,000 outstanding commanders. It ran 2,000 assessments on 125 ticks, at most 16 per tick, and ended 124 ticks with work still due. The cold 160 ticks took 2.453 ms after explicit configuration. Enabling the first controller materialises the graph and retained signals. Configuration times below cover all policy commands. The baseline does some of this work on its first tick.

| Workload | Inline decision bytes | Retained buffers | Buffer capacity bytes | Manual authority bytes | Assisted authority bytes | Enable all ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Free Play | 6,000 | 18 | 1,984 | 89,116 | 104,981 | 0.069 |
| Army attack | 7,800 | 25 | 2,752 | 146,910 | 165,844 | 0.084 |
| 1,000 | 60,000 | 200 | 22,400 | 345,285 | 519,362 | 1.849 |
| 5,000 | 300,000 | 1000 | 112,000 | 1,693,285 | 2,562,962 | 7.658 |
| 10,000 | 600,000 | 2000 | 224,000 | 3,378,286 | 5,117,463 | 15.396 |
| 20,000 | 1,200,000 | 4000 | 448,000 | 6,771,286 | 10,249,463 | 34.651 |

The allocation figures count non-empty capacities for candidate, subordinate, reserve and child-plan vectors. They exclude allocator overhead, tree nodes and temporary allocations. Authority bytes measure the size of the canonical encoding. Timings vary with machine load. These results give evidence for a bounded assessment queue on a quiet hierarchy. They cannot establish readiness for 20,000 simultaneously engaged units.

### A local movement order

Two otherwise identical eight-tick windows test one accepted movement order following the settled sample. One Division's leaf changes. Unrelated commands keep their scheduled dates. Saturated ticks can have identical evaluation counts even when the identities serviced differ.

| Units | Control decisions | With move | Earlier reviews | Leaf reductions | Child reductions | Final due |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 12 | 14 | 2 | 6 | 6 | 0 |
| 5,000 | 93 | 95 | 2 | 6 | 6 | 0 |
| 10,000 | 128 | 128 | 2 | 6 | 6 | 3 |
| 20,000 | 128 | 128 | 2 | 6 | 6 | 2 |

### Reproduce

The baseline example and shared fixture use pre-feature APIs. For the original measurement only those two files were added to a detached checkout of `63b5fd6`. Run the baseline on that checkout and again on the new revision. Run the Assisted example on the new revision.

```powershell
$env:CARGO_TARGET_DIR = "$env:TEMP/ech-intel-perf-v1"
$env:ECH_V3_ASSET_DIR = "E:/Project-Echelon/map-generation/output/northern-italy-v3"
New-Item -ItemType Directory -Force target/intelligence-v1 | Out-Null
cargo run --release --locked -p ech_sim --example intelligence_baseline -- target/intelligence-v1/intelligence-after.json
cargo run --release --locked -p ech_sim --example intelligence_benchmark -- target/intelligence-v1/intelligence-assisted.json
cargo test -p ech_sim --lib --test command_intelligence intelligence -- --include-ignored --nocapture
cargo test -p ech_app operational_ui::dossier -- --nocapture
```

The opt-in debug route adds `ECH_REINFORCEMENT_CAPTURE` (an output directory), `ECH_INTELLIGENCE_ROUTE=1`, `ECH_STRATEGIC_WIDTH` (1280 or 1920) and `ECH_REINFORCEMENT_SCALE` (1 or 1.25) to the demonstration launch above. Use fresh save and preference directories. It exercises rendered controls through Bevy input, with formation selection and fixed ticks supplied by the probe. It is instrumented native evidence. Physical mouse testing remains separate.
