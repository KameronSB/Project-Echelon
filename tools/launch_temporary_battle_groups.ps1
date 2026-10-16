$ErrorActionPreference = 'Stop'
$projectRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$taskRoot = Join-Path ([System.IO.Path]::GetTempPath()) 'Project-Echelon-temporary-battle-groups-v1'
$executable = Join-Path $taskRoot 'build-debug/debug/ech_app.exe'
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw "Build the isolated executable first: $executable (see docs/temporary-battle-groups-v1.md)."
}
$saveRoot = Join-Path $taskRoot 'saves/play'
$preferenceRoot = Join-Path $taskRoot 'hud-prefs/play'
New-Item -ItemType Directory -Force -Path $saveRoot, $preferenceRoot | Out-Null
$launch = New-Object System.Diagnostics.ProcessStartInfo
$launch.FileName = $executable
$launch.WorkingDirectory = $projectRoot
$launch.UseShellExecute = $false
# This child alone uses isolated saves/preferences. Existing games and the
# caller's environment retain their own paths. Start at the ordinary menu.
$launch.EnvironmentVariables['ECH_SAVE_DIRECTORY'] = $saveRoot
$launch.EnvironmentVariables['ECH_HUD_PREFS_DIRECTORY'] = $preferenceRoot
$game = [System.Diagnostics.Process]::Start($launch)
Write-Output "Project Echelon temporary battle groups: PID $($game.Id); saves $saveRoot"
