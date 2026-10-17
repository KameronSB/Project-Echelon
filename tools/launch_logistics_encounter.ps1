param([switch]$Direct)

$ErrorActionPreference = 'Stop'
$projectRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$taskRoot = Join-Path $projectRoot 'target/logistics-encounter-v1'
$saveRoot = Join-Path $taskRoot 'saves/play'
$preferenceRoot = Join-Path $taskRoot 'hud-prefs/play'
$scenario = if ($Direct) { 'italy-v3-logistics' } else { 'menu' }
& (Join-Path $PSScriptRoot 'launch_echelon.ps1') -Scenario $scenario -SaveDirectory $saveRoot -PreferenceDirectory $preferenceRoot
