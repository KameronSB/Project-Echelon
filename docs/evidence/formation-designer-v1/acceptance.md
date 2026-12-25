# Project Echelon · Formation Designer V1 acceptance

[Ten illustrated walkthroughs](../../formation-designer-v1.md) · [Commands and reviewers](commands.md) · [Changed files](changed-files.md) · [Observed outcomes](observations.json) · [Simulation benchmarks](headless.md) · [Native measurements](native.json)

The branch starts at `c162787b8ddfbf4d365c57938b9a7e7b6867587b`. F2 opens a country-owned library in the current game. Publishing and duplicating designs leave physical units, equipment, personnel, loans and command appointments unchanged. **Save Game** persists the library. The test fixture for the native reload guide produced a 98,529-byte game save.

## What was verified

| Check | Result |
|---|---|
| Formatting, check, strict Clippy and builds | Workspace formatting and all 41 included Rust sources passed. All-target check, all-feature Clippy with warnings denied, debug and release builds passed. The map tool printed usage. The game launched through Cargo and completed all eight Infantry Regiment stages. |
| Final workspace | **2,106 passed, 0 failed, 191 ignored** across 61 test result lines. The count includes child process output. The earlier full pass had 2,105 tests before the last selection regression. |
| Additional checks | 36 app opt-ins, 164 release opt-in passes outside the app, 16 transport passes and one corridor probe. The macro filter passed 42, overview 33 with one opt-in, the guide filter 30 and the three combined replay and combat suites nine. These overlap and are counted separately. See the command record for filters and exclusions. |
| Templates and countries | Both countries saved mixed Divisions with all 14 selectable Battalion classes, direct support, Regiments and a nested Brigade. A second version held five Regiments of five heavy artillery Battalions. Current light anti-tank Battalions still work in scenarios, saves and scale rosters. The editor rejects that legacy slot type. |
| Integrity | Unit tests cover command span advisories, blank groups, loops and invalid parents, duplicate membership, repeated groups after reorder, owner changes, invalid revision order, stale edits, bounds, rejected commands and canonical decoded history. All twelve company types were priced once in both allocation modes. |
| Combat | Both attacker factions, deliberate direct attacks, forbidden cancellation by another country, last affordable volley, policy changes, out-of-range and refused retargeting, shared attacks, retained manual control and future support selection were exercised. The latest eight app checks include marker priority, eligibility and current engagement membership. |
| Native walkthroughs | All **48** candidate release guides passed. These include the ten new exercises, nine Combat Support V2, ten artillery, eight roles, eight strategic redeployment and three older command exercises. Three archived guide controls also passed. |
| Country input and zoom | All **13** debug probes passed. Sides A and B each exercised assigned, unassigned, stacked, selection and transport orders. In the selection checks A captured at tick 86 and held at 134, B at 84 and 132. Ten members reassembled at ticks 75 and 48 respectively. Each wheel traversed Tactical → Regiment → Division → Corps → Regional and back, preserving selection and authority. The V2 close, macro, local breakdown, terrain-only and restored-close probe preserved authority and issued no commands. |

The native gallery and performance captures use the release binary identified as `candidate-app` and `scale-client` in the [hash record](observations.json). The final application change in `d43bcd4` restricts marker selection to current engagements. It was rebuilt as `review-client` and tested in the workspace and focused command-line checks. The gallery and timing runs predate that selection filter. The last change has no simulation code.

## Desktop input

Three paths mattered for the combat correction.

1. With the old order handler, right-clicking the existing fight at (1, 2) with U1061 issued an advance and immediately created **Battle 2** against U2063. Direct attack remains an explicit, adjacent action. The new contextual path asks for indirect support by battle ID. Refusal leaves existing orders intact.
2. A direct attack with no march gave `NoMovementPlan(UnitId(1))` on Halt in the original handler. The replacement withdraws only selected current attackers, preserves unrelated participation and sets a manual hold. The engagement index also excludes historical attackers from marker selection. A test starts with six active attackers and one reserve. After one withdrawal the report retains that attacker while the selection contains only the six remaining participants.
3. A projected counter could block marker input. The pointer test recreates this conflict, including the priority of genuine panels. The release guide clicked the label at the intended map location and asserted the selected battle ID. The physical click check below exercised the overlap.

The Windows Computer Use check used a separate 1280 × 720 game window with a 30-pixel title area, temporary preferences and saves. These are measured window coordinates from this run. They are not fixed click targets used by the game.

| Observed input | Observed state |
|---|---|
| Left click (747, 197) where the label covered the red counter | The battle over (1, 2) opened with the correct attacking and defending participants. |
| Select U1061 at (832, 313), then right click (747, 198) | Hold fire refused indirect support for Battle 1. No march or second battle appeared. |
| Auto at (54, 362), then right click (749, 196) | Battle 1 was accepted. The assignment indicator changed colour and the gun remained at (0, 1) out of contact. The separate time-running guide recorded six support points and 19 ammunition at tick 168. |
| Left click (722, 207), then Halt at (756, 550) | The toolbar selected U1001. The report showed withdrawal and the battle ended at tick 164. The guide separately verified manual control at (0, 2) at tick 168. |
| F2, Brigade at (433, 154), Heavy anti-tank at (506, 567), Save template at (859, 106) | The new #1 v1 showed 1,015 people, including 100 in HQ and 712 regulars, 276 NCOs and 27 officers overall. |

The candidate window was closed after this check. An additional archived Free Play instance reached its opening. Window capture timed out and the user stopped Computer Use with Escape during recovery. No more desktop input was issued. The old marker failure is evidenced by the input conflict in code and tests. A separate physical reproduction on that archived build remains unconfirmed. The native logs also reported the existing missing Vulkan overlay and 66 unresolved river candidates with mandatory Po topology complete. No overlay settings or map data changed.

## Persistence and replay

The independent worker received only save bytes and the installed V3 map. All **49 states** from tick 164 through 212 matched, including publication, a nonadjacent assignment, a later duplicate for each country, support expenditure and Halt. Saving immediately after loading reproduced the original bytes. The legacy V18 artillery and V19 support checkpoints passed. The previous 1,000-unit player save resumed at tick 24, matched the next 256 ticks and brought all 1,000 units to their destinations. The 600-tick uncommanded, Hold and Capture and Hold traces matched their archived files byte for byte. [Detailed replay procedures and digests](headless.md#save-integrity-and-independent-replay) accompany the [integrated checks](observations.json).

## Movement and rendering

The [simulation report](headless.md) gives the allocation, memory, route, p50, p95, p99 and maximum tick costs for mixed orders, mass transport, loans and combat at 1k, 5k, 10k and 20k. Each synthetic worker delivered 280 ticks. Both countries together held 64 mixed designs with 896 Battalion and 768 company slots. The lead's integrated rerun matched all 16 independent outcomes, work records and digests after excluding timing and process measurements.

At 20k, the synthetic mixed march used **397,831 allocation requests**, down from 520,999. The mass transport count fell from 647,090 to 447,717. The empty and populated updated builds made identical tick allocations. The mixed march required 23,000 admission searches and 5,371,630 visited nodes, then zero additional searches. Its populated active tick times were 8.57 / 32.70 / 46.27 / 50.89 ms and its active throughput was 83.8 ticks/s, below speed 5's 96 ticks/s. Mass transport achieved 36.8 ticks/s and combat 211.6. Compiler activity and machine load varied across trials. Allocation counts, work and outcomes are more repeatable here than elapsed time.

### Rendered comparison

Sixteen 1920 × 1080 release captures used Auto view, the orthographic camera, AutoNoVsync and the existing scalability fixture. It mixes actual support Battalions and strategic redeployment. The 20k fixture contains 500 of each gun class, 1,000 each of light and heavy anti-tank and anti-air, and 2,000 combat engineers. It reached 19,300 moving units, 4,800 four-unit stacks, 100 simultaneous battles, 650 artillery contributions and 800 duties apiece for anti-tank and engineers. Air duties stayed at zero. No editor was open. The populated-library cost was measured in the separate simulation matrix.

Each pair below is **archived V19 / candidate**. The first series ran controls and candidates in separate groups. The repeat interleaved candidate then control at each size. A separate archived desktop copy was open for the repeats under a different process name, outside the profiler's game count. Ambient load differed between series. For example, 1k tactical FPS was 265.5 / 158.9 initially and 208.1 / 201.6 on the repeat. Two observations do not establish a stable performance change. Peak memory is the largest sampled Windows working set for that process. Admission is timed separately.

| Units | Mixed FPS, first | Mixed FPS, repeat | Combat FPS, first | Combat FPS, repeat | Peak working set, repeat (MiB) | Movement admission, repeat (ms) |
|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | 112.67 / 83.93 | 92.50 / 95.17 | 217.86 / 146.72 | 169.07 / 170.79 | 844.20 / 844.80 | 26.59 / 25.16 |
| 5,000 | 45.77 / 42.23 | 41.24 / 40.46 | 114.16 / 101.78 | 97.23 / 97.04 | 920.10 / 919.40 | 99.36 / 92.09 |
| 10,000 | 25.61 / 21.34 | 23.21 / 23.07 | 71.52 / 63.25 | 64.64 / 66.51 | 1,018.90 / 1,018.50 | 192.71 / 176.80 |
| 20,000 | 14.58 / 13.82 | 12.54 / 12.03 | 41.74 / 44.19 | 37.20 / 38.47 | 1,145.20 / 1,135.60 | 391.59 / 354.51 |

Across every pair the map, authority digests, specialism counts, zoom mix, ticks, battles, counter visits, new roots and peak face counts matched. The candidate wrote two more wheel images at 10k and 20k in each series. Movement wrote one more at 10k and one fewer at 20k. Both trials recorded the following total route work and command summary visits.

| Units | Searches | Nodes | Leaf visits V19 | Leaf visits candidate | Child visits both |
|---:|---:|---:|---:|---:|---:|
| 1,000 | 965 | 7,865 | 17,443 | 5,548 | 7,968 |
| 5,000 | 4,825 | 42,345 | 87,208 | 27,743 | 39,828 |
| 10,000 | 9,650 | 85,445 | 174,409 | 55,484 | 79,647 |
| 20,000 | 19,300 | 171,645 | 348,825 | 110,975 | 159,300 |

**20k mixed movement remains slow.** Over 24 active frames the mean fixed-tick batch fell from 15.83 to 15.09 ms in the first series and from 17.56 to 17.03 ms in the repeat. Mean PostUpdate rose from 34.72 to 37.59 ms and from 41.49 to 43.97 ms respectively. On the repeat, the candidate's micro and macro counter updates averaged 24.72 and 16.51 ms, while formation projection averaged 0.36 ms. The active window covered 234,625 micro visits and 178,375 macro visits with no new roots. These timings include overlapping scopes. They should not be added to the full frame time. Movement admission still took 354.51 ms in the repeat. A faster end-to-end march was not demonstrated.

### Frame distributions

Times below are milliseconds for the interleaved candidate run. Each run captured 900 frames and delivered 368 scripted ticks with no recorded discarded time or backlog. This forced schedule cannot establish sustained real-time speed. Each of the first four views covers stationary, pan, OOB and running segments. The active movement subset covers 24 of the 64 movement ticks through arrival. The [raw paired data](native.json) include the full phase, per-tick distributions and both trials. FPS uses elapsed time across measured intervals. A short phase can have identical p99 and maximum.

| Units | Phase | Frames | FPS | p50 | p95 | p99 | Max | Ticks |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | strategic | 149 | 246.93 | 3.98 | 4.83 | 6.47 | 7.48 | 60 |
| 1,000 | operational | 149 | 236.46 | 4.10 | 5.60 | 6.30 | 7.40 | 60 |
| 1,000 | tactical | 149 | 201.61 | 4.54 | 6.47 | 8.21 | 46.24 | 60 |
| 1,000 | crowded | 149 | 225.73 | 4.09 | 5.09 | 6.92 | 47.09 | 60 |
| 1,000 | wheel | 71 | 145.74 | 6.53 | 9.45 | 22.57 | 22.57 | 0 |
| 1,000 | selection | 47 | 168.02 | 5.62 | 8.50 | 15.37 | 15.37 | 0 |
| 1,000 | dense | 51 | 224.70 | 4.31 | 5.45 | 7.78 | 7.78 | 0 |
| 1,000 | mixed, active | 24 | 95.17 | 8.94 | 18.24 | 25.83 | 25.83 | 24 |
| 1,000 | combat | 63 | 170.79 | 5.18 | 8.76 | 9.07 | 9.07 | 64 |
| 5,000 | strategic | 149 | 213.75 | 4.54 | 5.58 | 8.07 | 11.62 | 60 |
| 5,000 | operational | 149 | 147.45 | 6.01 | 10.64 | 14.04 | 14.48 | 60 |
| 5,000 | tactical | 149 | 170.37 | 5.27 | 7.43 | 12.09 | 53.34 | 60 |
| 5,000 | crowded | 149 | 159.09 | 5.98 | 7.39 | 9.01 | 48.59 | 60 |
| 5,000 | wheel | 71 | 80.86 | 12.62 | 19.02 | 24.85 | 24.85 | 0 |
| 5,000 | selection | 47 | 141.28 | 7.03 | 9.66 | 15.68 | 15.68 | 0 |
| 5,000 | dense | 51 | 167.48 | 5.59 | 8.89 | 12.66 | 12.66 | 0 |
| 5,000 | mixed, active | 24 | 40.46 | 22.53 | 43.50 | 48.26 | 48.26 | 24 |
| 5,000 | combat | 63 | 97.04 | 6.67 | 21.81 | 25.24 | 25.24 | 64 |
| 10,000 | strategic | 149 | 178.41 | 5.36 | 6.67 | 10.29 | 19.94 | 60 |
| 10,000 | operational | 149 | 126.38 | 7.17 | 11.18 | 18.94 | 20.41 | 60 |
| 10,000 | tactical | 149 | 148.84 | 6.03 | 9.17 | 12.70 | 52.32 | 60 |
| 10,000 | crowded | 149 | 133.20 | 6.91 | 9.17 | 14.45 | 50.49 | 60 |
| 10,000 | wheel | 71 | 56.88 | 15.76 | 30.15 | 39.80 | 39.80 | 0 |
| 10,000 | selection | 47 | 132.53 | 7.52 | 9.45 | 16.44 | 16.44 | 0 |
| 10,000 | dense | 51 | 137.04 | 6.75 | 10.79 | 14.00 | 14.00 | 0 |
| 10,000 | mixed, active | 24 | 23.07 | 41.66 | 87.66 | 90.72 | 90.72 | 24 |
| 10,000 | combat | 63 | 66.51 | 7.70 | 38.29 | 39.54 | 39.54 | 64 |
| 20,000 | strategic | 149 | 138.72 | 6.81 | 9.22 | 13.47 | 39.16 | 60 |
| 20,000 | operational | 149 | 115.54 | 7.99 | 11.61 | 20.84 | 21.24 | 60 |
| 20,000 | tactical | 149 | 140.02 | 6.36 | 9.32 | 13.71 | 52.81 | 60 |
| 20,000 | crowded | 149 | 106.77 | 8.35 | 11.94 | 20.95 | 52.34 | 60 |
| 20,000 | wheel | 71 | 46.16 | 18.58 | 40.40 | 56.29 | 56.29 | 0 |
| 20,000 | selection | 47 | 110.57 | 8.67 | 11.38 | 17.28 | 17.28 | 0 |
| 20,000 | dense | 51 | 96.79 | 9.68 | 14.55 | 18.65 | 18.65 | 0 |
| 20,000 | mixed, active | 24 | 12.03 | 78.88 | 164.46 | 192.36 | 192.36 | 24 |
| 20,000 | combat | 63 | 38.47 | 9.78 | 78.81 | 81.01 | 81.01 | 64 |

## Scope and limits

- The library is session-local. Limits are 64 groups, 256 Battalion slots, 24 companies per Regiment, 64 UTF-8 bytes per name, 4,096 revisions and 8 MiB of library data. Compositions within those bounds can exceed advised command span.
- HQ prices, class kits and support prices are planning assumptions. Organic anti-tank projects through the existing support cap. The other eleven companies have cost and allocation information only. There are no company map entities or new combat formulas.
- [Future recruitment](../../formation-template-architecture-v1.md#future-recruitment-boundary) and [reorganisation and appointments](../../formation-designer-support.md#future-deployment-and-reorganisation-contract) require separate transactions. V1 adds no live conversion, replacement economy, promotion, succession, physical rail, air operations, network transport or map regeneration.
- See the [version and authority boundaries](../../architecture.md#formation-designer-v1) and [input guide](../../formation-designer-v1.md#three-combat-gestures) for control, persistence and targeting details.
