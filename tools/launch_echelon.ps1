param(
    [string]$Scenario = 'menu',
    [string]$BuildDirectory,
    [string]$SaveDirectory,
    [string]$PreferenceDirectory,
    [switch]$BuildOnly,
    [switch]$Wait
)

$ErrorActionPreference = 'Stop'
$projectRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (-not $BuildDirectory) {
    $hasher = [Security.Cryptography.SHA256]::Create()
    try {
        $workspaceKey = ([BitConverter]::ToString($hasher.ComputeHash(
            [Text.Encoding]::UTF8.GetBytes($projectRoot.ToLowerInvariant())
        ))).Replace('-', '').Substring(0, 12).ToLowerInvariant()
    } finally { $hasher.Dispose() }
    $BuildDirectory = Join-Path ([IO.Path]::GetTempPath()) "Project-Echelon-build/$workspaceKey"
}
$BuildDirectory = [IO.Path]::GetFullPath($BuildDirectory)
$executable = Join-Path $BuildDirectory 'debug/ech_app.exe'
$running = @(Get-Process -Name ech_app -ErrorAction SilentlyContinue | Where-Object {
    $_.Path -and [string]::Equals($_.Path, $executable, [StringComparison]::OrdinalIgnoreCase)
})
if ($running.Count -gt 0) {
    throw "Close this Project Echelon instance before rebuilding: PID $($running.Id -join ', '), $executable."
}

New-Item -ItemType Directory -Force -Path $BuildDirectory | Out-Null
# This checkout's generated, ignored configuration also fixes plain cargo run.
# Existing custom Cargo configuration remains owned by the user.
$localConfig = Join-Path $projectRoot '.cargo/config.toml'
$legacyConfig = Join-Path $projectRoot '.cargo/config'
if (-not (Test-Path -LiteralPath $localConfig) -and -not (Test-Path -LiteralPath $legacyConfig)) {
    New-Item -ItemType Directory -Force -Path (Split-Path $localConfig) | Out-Null
    $tomlDirectory = $BuildDirectory.Replace('\', '/').Replace('"', '\"')
    $configuration = @"
# Generated local build location by tools/launch_echelon.ps1; not a portable repository setting.
[build]
target-dir = "$tomlDirectory"

[profile.dev]
debug = 0
incremental = false

[profile.test]
debug = 0
incremental = false
"@
    [IO.File]::WriteAllText($localConfig, $configuration, (New-Object Text.UTF8Encoding($false)))
    Write-Output "Configured this checkout's cargo run to build in $BuildDirectory"
}

$savedBuildEnvironment = @{}
foreach ($setting in @('CARGO_PROFILE_DEV_DEBUG', 'CARGO_PROFILE_TEST_DEBUG', 'CARGO_INCREMENTAL')) {
    $savedBuildEnvironment[$setting] = [Environment]::GetEnvironmentVariable($setting, 'Process')
    [Environment]::SetEnvironmentVariable($setting, '0', 'Process')
}
try {
    Push-Location $projectRoot
    try {
        Write-Output "Building Project Echelon in $BuildDirectory"
        & cargo build --locked -p ech_app --target-dir $BuildDirectory
        if ($LASTEXITCODE -ne 0) { throw "Project Echelon build failed (exit $LASTEXITCODE)." }
    } finally { Pop-Location }
} finally {
    foreach ($setting in $savedBuildEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($setting, $savedBuildEnvironment[$setting], 'Process')
    }
}
if ($BuildOnly) { return }

$launch = New-Object Diagnostics.ProcessStartInfo
$launch.FileName = $executable
$launch.WorkingDirectory = $projectRoot
$launch.UseShellExecute = $false
if ($Scenario -ne 'menu') {
    if ($Scenario -notmatch '^[a-z0-9-]+$') { throw 'Scenario must be a CLI alias, or menu.' }
    $launch.Arguments = "--scenario=$Scenario"
}
if ($SaveDirectory) {
    $SaveDirectory = [IO.Path]::GetFullPath($SaveDirectory)
    New-Item -ItemType Directory -Force -Path $SaveDirectory | Out-Null
    $launch.EnvironmentVariables['ECH_SAVE_DIRECTORY'] = $SaveDirectory
    Write-Output "Saves: $SaveDirectory"
}
if ($PreferenceDirectory) {
    $PreferenceDirectory = [IO.Path]::GetFullPath($PreferenceDirectory)
    New-Item -ItemType Directory -Force -Path $PreferenceDirectory | Out-Null
    $launch.EnvironmentVariables['ECH_HUD_PREFS_DIRECTORY'] = $PreferenceDirectory
}
$game = [Diagnostics.Process]::Start($launch)
Write-Output "Project Echelon started: PID $($game.Id); scenario $Scenario"
if ($Wait) {
    $game.WaitForExit()
    if ($game.ExitCode -ne 0) { throw "Project Echelon exited with code $($game.ExitCode)." }
}
