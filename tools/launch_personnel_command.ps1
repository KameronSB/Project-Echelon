param(
    [string]$BuildDirectory = (Join-Path ([IO.Path]::GetTempPath()) 'ech-personnel-command-v1/build'),
    [string]$SaveDirectory = (Join-Path $env:LOCALAPPDATA 'Project Echelon/personnel-command-v1/saves'),
    [string]$PreferenceDirectory = (Join-Path $env:LOCALAPPDATA 'Project Echelon/personnel-command-v1/preferences'),
    [switch]$Menu,
    [switch]$BuildOnly,
    [switch]$Wait
)

$ErrorActionPreference = 'Stop'
$scenario = if ($Menu) { 'menu' } else { 'personnel-command' }
& (Join-Path $PSScriptRoot 'launch_echelon.ps1') -Scenario $scenario `
    -BuildDirectory $BuildDirectory -SaveDirectory $SaveDirectory `
    -PreferenceDirectory $PreferenceDirectory -BuildOnly:$BuildOnly -Wait:$Wait
