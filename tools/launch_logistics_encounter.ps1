param([switch]$Direct)

$ErrorActionPreference = 'Stop'
$projectRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$taskRoot = Join-Path $projectRoot 'target/logistics-encounter-v1'
$executable = Join-Path $taskRoot 'build-debug/debug/ech_app.exe'
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw "Build the isolated executable first: $executable (see docs/logistics-encounter-v1.md)."
}
$saveRoot = Join-Path $taskRoot 'saves/play'
$preferenceRoot = Join-Path $taskRoot 'hud-prefs/play'
New-Item -ItemType Directory -Force -Path $saveRoot, $preferenceRoot | Out-Null
$launch = New-Object System.Diagnostics.ProcessStartInfo
$launch.FileName = $executable
$launch.WorkingDirectory = $projectRoot
$launch.UseShellExecute = $false
# Only this child process receives these paths. The caller's environment,
# existing game processes and normal preferences/save directories are untouched.
$launch.EnvironmentVariables['ECH_SAVE_DIRECTORY'] = $saveRoot
$launch.EnvironmentVariables['ECH_HUD_PREFS_DIRECTORY'] = $preferenceRoot
if ($Direct) { $launch.Arguments = '--scenario=italy-v3-logistics' }
$game = [System.Diagnostics.Process]::Start($launch)
Write-Output "Project Echelon isolated logistics launch: PID $($game.Id); saves $saveRoot"
