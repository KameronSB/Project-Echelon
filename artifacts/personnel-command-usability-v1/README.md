# Personnel and command review evidence

The [implementation report](../../docs/personnel-command-usability-v1.md) explains
the rules, verification commands, profiling conditions and limitations.

The two `2026-11-07-*.png` files are fresh mainline-review captures: explicit
shortages/connection wording at 1280x720 and the settled Side B HQ list after
actual save/load. The corrected probe waits for the load notice to close and
ordinary HUD updates to resume before capturing the restored interface. It also
asserts the current-side top label and Division 240 list. Both images were
visually reviewed. These use rendered framework handlers, not OS gestures.
Windows computer-use found the interactive game but window capture timed out
twice; physical-input acceptance remains open.

Current raw checks, eleven native captures, paired retained-UI measurements and
isolated play data remain in `%TEMP%/ech-personnel-close-v1/`. The report records
fresh results and explicitly separates them from the historical evidence below.

The three original PNGs are selected from the earlier successful wrapper launch
(`native-wrapper-final-03`, exit 0). They show actual physical 1920x1080 and
1280x720 rendering. The probe activates rendered production controls through
framework input; physical operating-system gestures were not tested. It also
verifies conversion, HQ assignment, faction scoping and real Save/Load with
unchanged authoritative state and controlled Side B retained.

The JSON files retain repeated release simulation measurements, feature-off
baseline checks, process memory observations and debug retained-widget scale
measurements. Widget timings exclude layout, text shaping and rendering. Native
rendering was measured separately on the 82-unit demonstration; large-world
graphical responsiveness remains unmeasured.

Raw logs, all eleven native captures and process traces remain in
`%TEMP%/ech-personnel-command-v1/`. The player's original game remained running,
and all 69 inventoried protected assets/executable/saves/preferences retained
their SHA256 values.
