# Run from the repository root in a fresh PowerShell with the debug binary.
# Passive mode leaves HQ selection, right-click and resume to native input.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateSet('A','B')][string[]]$Side = @('A','B'),
    [ValidateSet('assigned','unassigned','stacked','selection')][string[]]$Mode = @('unassigned','assigned'),
    [switch]$Passive
)
$Binary = (Resolve-Path -LiteralPath $Binary -ErrorAction Stop).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a fresh evidence directory.' }
if (Get-ChildItem Env:ECH_*) { throw 'Use a fresh shell with no ECH_ settings.' }
if ($Mode -contains 'stacked' -and ($Side -contains 'A' -or $Passive)) { throw 'Use -Side B for the scripted shared HQ case.' }
if ($Mode -contains 'selection' -and ($Side -contains 'B' -or $Passive)) { throw 'Use -Side A for the scripted rectangle case.' }
$failed = 0
try {
    foreach ($faction in $Side) {
        foreach ($route in $Mode) {
            $dir = Join-Path $OutputDirectory "$faction-$route"
            $env:ECH_SAVE_DIRECTORY = Join-Path $dir 'saves'
            $env:ECH_HUD_PREFS_DIRECTORY = Join-Path $dir 'prefs'
            $env:ECH_FORMATION_MARCH_CAPTURE = $dir
            $env:ECH_AUTHORITY_GATE = $route
            if ($Passive) { $env:ECH_AUTHORITY_PASSIVE = '1' }
            New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY -ErrorAction Stop | Out-Null
            $log = Join-Path $dir 'run.log'
            & $Binary --scenario=free-play "--faction=$faction" *> $log
            $code = $LASTEXITCODE
            "$faction-$route exited $code"
            if ($code -or !(Select-String -LiteralPath $log -SimpleMatch 'Project Echelon gate PASS' -Quiet)) {
                $failed++
                Get-Content -LiteralPath $log -Tail 15
            }
        }
    }
} finally {
    foreach ($name in @('ECH_SAVE_DIRECTORY','ECH_HUD_PREFS_DIRECTORY','ECH_FORMATION_MARCH_CAPTURE','ECH_AUTHORITY_GATE','ECH_AUTHORITY_PASSIVE')) {
        [Environment]::SetEnvironmentVariable($name,$null,'Process')
    }
}
exit $failed
