$ErrorActionPreference = 'Stop'
$taskRoot = Join-Path ([System.IO.Path]::GetTempPath()) 'Project-Echelon-temporary-battle-groups-v1'
$saveRoot = Join-Path $taskRoot 'saves/play'
$preferenceRoot = Join-Path $taskRoot 'hud-prefs/play'
& (Join-Path $PSScriptRoot 'launch_echelon.ps1') -SaveDirectory $saveRoot -PreferenceDirectory $preferenceRoot
