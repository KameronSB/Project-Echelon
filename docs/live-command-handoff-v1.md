# Project Echelon | Live Command Reorganisation and Operational Handoff V1

Start **Northern Italy — Free Play** in a checkout with the [V3 package](northern-italy-v3-package.md) installed. From PowerShell at the repository root, run `.\tools\launch_echelon.ps1 -Scenario free-play`. Choose a country and pause while learning the controls.

## Command and duty

The [V1.1 smoke guide](command-ux-v11.md) covers current movement behaviour.
A reviewed reporting change or **U** can retain the command's own march,
including a completed assembly hold. Assigning a frontline can replace those
orders. If a higher command owns a protected march, choose **Organise →
Review blocking march** to inspect its members before deciding whether to
cancel that order. **Cancel pending handoff** leaves the march in place.

Open **Organise** from the shelf or Order of Battle. Select a formation or an individual physical Battalion. **Command** counts current effective manoeuvre Battalions. **Frontage**, **Offence** and **Defence** count the actual assigned units or retained participants, including a paused attack. The same Battalion may have several duties. Do not add these numbers together.

| Intent | Control and result |
| --- | --- |
| Change superior | Right-click a compatible commander card, drag a selection onto it or choose **Transfer to…** and a destination. A Division dropped on an Army goes through a Corps chooser. A live transfer reviews and releases affected duties at the source. The destination gains command membership only. |
| Change several commands | Ctrl-click to toggle formation rows or Shift-click for a range. The group must have compatible destinations. A single invalid member prevents the entire change. |
| Operate alone | Drop onto **Independent Commands** or choose **Detach to independence**. A Corps created under an Army keeps its original HQ, personnel and organic record. |
| Restore the organic superior | Choose **Return to organic command**. Members of a group must have the same home command. A command with no organic superior can use independence. |
| Assign a Battalion | Select its physical counter or OOB entry. Choose a compatible Regiment or Corps, or detach it for manual command. No physical HQ is created. A lower formation sharing a host HQ cannot take that HQ with it. |
| Borrow temporarily | Use the existing battle group at an eligible host. **Release temporary attachment** returns an individual loan when safe. For changes affecting other plans, review the existing battle group handoff. A loan must expire or be returned before enduring reassignment. |
| Reinforce an operation | **Join frontline** only changes Corps frontage. **Join operation** also admits the formation to the applicable existing defence and active or paused offensive. A frontage-only arrival can upgrade later. |
| Withdraw | **Remove from operation** releases the selected formation from that front and its operational rosters. Its superior remains the same. Other commands retain their objectives and participants. |
| Use a reserve | **Designate as reserve**, **Commit reserve** and **Release reserve** use the existing superior's reserve rules. Release a player designation before transferring its participants. |
| Wait or cancel | A pending request identifies the affected command, destination, original duties and reason. Current ownership stays in force. **Cancel pending handoff** cancels just the request. |

Review the names, affected Battalions, immediate or deferred status and retained duties. **Confirm** submits the request. The simulation checks the review again. A changed, unsafe or unsupported request reports the blocker. A preview does not solve geometry or reserve space.

## Limits and guarantees

- Reporting follows an active operational assignment, then an explicit independence period, then the organic superior. Assignment expiry remains inclusive. Independence periods are half-open. Assignment validation includes future cycles, scheduled children and return capacity for loans.
- The national command checks up to 32 selected roots. It validates the entire change on an unpublished simulation copy before committing. Positions, national ownership, manpower, stocks, physical HQs and valid manual queues are preserved. This is operational reorganisation only.
- A Corps sector admits Division, Brigade and Regiment commands with an independent command node. A single Battalion cannot become a sector controller. Withdraw the responsible formation before moving a member out of a dynamically staffed active branch. Finish conflicting local attacks, point objectives, fallback, relief or exploitation work first. An independently authored front needs explicit resolution by its owner.
- An Army delegates to Corps. Admission splits a suitable neighbouring sector using contiguous weighted groups. Release returns its frontage to adjacent Corps. Other sectors retain their source IDs. An unresolved front, insufficient width or staffing, a new critical deficit, or the loss of the final sector prevents the transaction. Changes in Battalion condition do not trigger continuous repartitioning.
- A running or paused Army attack keeps its existing lanes. A newly admitted Corps initially receives frontage. To give it an attack lane, cancel execution and edit the retained Army objective. A Corps owning a live attack lane must finish or cancel execution before releasing that lane. A Division can join or withdraw within an eligible existing lane. No transfer automatically cancels the parent attack.
- Each admitted amendment preserves surviving participants, the failed-contact latch, breach provenance and exploitation depth. Rejoining a removed participant reuses its retained history. Manual orders continue to take precedence.
- A request blocked by combat, relocation or essential coverage can wait. Move replacements onto the affected front, let combat finish, or release relocation. Completed relocation can still hold its position. The simulation rechecks every four ticks in request order and expires the request at 96 ticks. Pausing stops this clock. An intervening change of members, command or relevant operational intent can reject it. At most 16 requests can wait. The last 64 records retain pending work ahead of old terminal records. [Save format eight](save-load-v1.md#command-handoff-extension) retains this state.

## Manual checklist

1. **A** Form an Army from the first four independent commands, leaving the 3rd Infantry Division outside. Draw a sufficiently long front, activate defence and execute an Army offensive. Reinforce through the Army card. Check 34 under command, with 25 attackers. Use **Join operation** on the 3rd Division and verify nine assigned to the chosen Corps and 34 total attackers.
2. **B and E** Remove the 3rd Division. Check its reporting line and the Army objective, then rejoin. Transfer directly to the other Corps. Compare its position, stocks, personnel and owner with the pre-transfer state. The other Corps gains nine members without automatically admitting nine attackers.
3. **C** In a fresh session form two Armies. Detach an automatically created Corps from one. Check its HQ and command subtree, give it an independent order and finish that duty. Assign it to the other Army, then return it to its organic Army.
4. **D** Pick a Battalion outside the active roster, attach it to a Corps, detach it and return it to its Regiment. Check that only one physical counter and the original personnel remain. Repeat with a temporary loan and release it from the host.
5. **F and H** Reposition an idle Division. Before arrival, request a transfer or detachment. Verify that reporting changes immediately and the Division's own movement continues. Save and reload. For a protected shared march, open `march-pending`, cancel the request and check that the superior and march stay unchanged. Reopen it, review and cancel the superior's move and advance four ticks. Check the renewed decision. Repeat with combat or a sole holder. Check that engagements and critical coverage are protected.
6. **G** With an Army on a resolved defensive front, attach another Corps. Check that joining the Army gives it no sector. Use **Join operation**, inspect the shared boundaries and then remove the Corps. Verify coverage and the original authored master front. Try a short line and check that rejection leaves the old sectors intact.
7. **Drawing** Start, turn and release offensive, offensive edit and fallback strokes over occupied tiles at close, formation and macro zoom. The line should follow terrain under the cursor without selecting counters or opening stack trays. Check that HUD controls still block map input and Escape cancels the draft. Exit the tool and verify normal counter selection.

## Repeatable evidence

Run the following in a fresh PowerShell session at the repository root. Each invocation creates separate settings, screenshots and saves.

```powershell
$dir = Join-Path $PWD ("target/handoff-v1/probe-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
$env:ECH_REINFORCEMENT_CAPTURE = $dir
$env:ECH_HANDOFF_ROUTE = '1'
$env:ECH_HANDOFF_PENDING = '1'
$env:ECH_STRATEGIC_WIDTH = '1920'
.\tools\launch_echelon.ps1 -BuildDirectory "$env:TEMP/ech-northern-italy-unified-v1/build" -Scenario free-play -SaveDirectory "$dir/saves" -PreferenceDirectory "$dir/prefs" -Wait
```

For the Corps-first route set `ECH_REINFORCEMENT_COUNTRY=B`, `ECH_REINFORCEMENT_CORPS_FIRST=1` and `ECH_STRATEGIC_WIDTH=1280` before launching. Use a fresh directory. The native run uses framework pointer events, selection adapters, sampled strokes, a player command to set up relocation and the save browser handlers. Physical mouse, keyboard and drag acceptance remain manual.

The following tests cover real V3 hierarchy and participant work, plus deterministic fixtures for combat, timeouts, loans, save continuation and occupied-tile gestures.

```powershell
cargo test -p ech_sim --test command_reinforcement -- --include-ignored --nocapture
cargo test -p ech_sim --lib handoff -- --nocapture
cargo test -p ech_sim --lib army_sector
cargo test -p ech_app occupied_hex -- --nocapture
```

The V3 test repeats each review 32 times, asserts no topology rebuild or command summary refresh during review, and records admission work separately. In a Windows debug run, 32 reviews took 1.15–6.06 ms in total depending on the action. Joining a Division took 5.6 ms, transferring it from a running attack took 4.3 ms and adding a Corps sector took 12.2 ms. Adding and releasing the Corps rebuilt three and one frontages respectively. These are local observations. Timing has no effect on decisions.
