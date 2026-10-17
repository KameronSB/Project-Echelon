# Personnel and command review evidence

The [implementation report](../../docs/personnel-command-usability-v1.md) explains
the rules, verification commands, profiling conditions and limitations.

The three PNGs are selected from the final successful isolated wrapper launch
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
