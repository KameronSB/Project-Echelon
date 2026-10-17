param([switch]$Menu, [switch]$Wait)

$ErrorActionPreference = 'Stop'
$demoRoot = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Project Echelon/battle-groups-supply-demo'
$scenario = if ($Menu) { 'menu' } else { 'battle-groups-supply' }
& (Join-Path $PSScriptRoot 'launch_echelon.ps1') -Scenario $scenario `
    -SaveDirectory (Join-Path $demoRoot 'saves') `
    -PreferenceDirectory (Join-Path $demoRoot 'preferences') -Wait:$Wait
