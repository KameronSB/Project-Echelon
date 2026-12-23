[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Executable,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [string] $MapDirectory,
    [ValidateSet('manual','milan','dual','battle')] [string[]] $Cases = @('manual','milan','dual','battle'),
    [ValidateSet(0,1000,5000,10000,20000)] [int] $PhysicalUnits = 0,
    [switch] $ScaleViews,
    [switch] $Scalability,
    [switch] $ScaleScreenshots,
    [switch] $AllowOtherGame,
    [int[]] $IdleLauncherIds = @(),
    [switch] $RenderDiagnostics,
    [switch] $SampleTimeline
)
$ErrorActionPreference = 'Stop'
if ($ScaleScreenshots) { $Scalability = $true }
if ($Scalability) { $ScaleViews = $true }
if ($ScaleViews -and !$PhysicalUnits) { throw '-ScaleViews requires -PhysicalUnits.' }
if ($ScaleViews) { $SampleTimeline = $true }
if ($PhysicalUnits -and ($Cases.Count -ne 1 -or $Cases[0] -ne 'manual')) {
    throw 'Use the manual frame script alone for the synthetic scale roster.'
}
$exePath = (Resolve-Path -LiteralPath $Executable).Path
$mapPath = (Resolve-Path -LiteralPath $MapDirectory).Path
$outputPath = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
# Runtime assets are resolved by the compiled application's checkout. A
# detached checkout must expose the same installed V3 package in its normal
# location. ECH_V3_ASSET_DIR also identifies the requested reference in logs.
[pscustomobject]@{
    executable = $exePath
    executableSha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $exePath).Hash
    mapDirectory = $mapPath
    mapSha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $mapPath 'northern_italy.echmap')).Hash
    renderDiagnostics = [bool]$RenderDiagnostics
    sampleTimeline = [bool]$SampleTimeline
    processor = $env:PROCESSOR_IDENTIFIER
    physicalUnits = $PhysicalUnits
    scaleViews = [bool]$ScaleViews
    scalability = [bool]$Scalability
    screenshots = [bool]$ScaleScreenshots
    coResidentGames = @(Get-Process -Name ech_app -ErrorAction SilentlyContinue | Select-Object Id,CPU,WorkingSet64,Responding)
    idleLaunchers = @(Get-Process -Name cargo -ErrorAction SilentlyContinue | Where-Object Id -in $IdleLauncherIds | Select-Object Id,CPU)
    logicalProcessors = $env:NUMBER_OF_PROCESSORS
} | ConvertTo-Json | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $outputPath 'run.json')
$memoryRows = [System.Collections.Generic.List[object]]::new()
$environment = @{}
$keys = @('ECH_TACTICAL_SCALE', 'ECH_SCALE_VIEWS', 'ECH_SCALABILITY', 'ECH_SCALABILITY_SCREENSHOTS', 'ECH_V3_ASSET_DIR', 'ECH_TIMING_CAPTURE', 'ECH_TIMING_AUTOSTART', 'ECH_ROOM_FIXED_BENCH',
    'ECH_TIMING_RENDER_DIAGNOSTICS', 'ECH_STACK_BATTLE_PROBE', 'ECH_FRONTAGE_REVIEW',
    'ECH_SAVE_DIRECTORY', 'ECH_HUD_PREFS_DIRECTORY', 'ECH_FREE_PLAY_OPPONENT', 'ECH_FREE_PLAY_SIDE', 'ECH_STRATEGIC_WIDTH')
foreach ($key in $keys) { $environment[$key] = [Environment]::GetEnvironmentVariable($key, 'Process') }
try {
    $env:ECH_V3_ASSET_DIR = $mapPath
    $env:ECH_SCALABILITY_SCREENSHOTS = if ($ScaleScreenshots) { '1' } else { $null }
    $env:ECH_SCALABILITY = if ($Scalability) { '1' } else { $null }
    $env:ECH_SCALE_VIEWS = if ($ScaleViews) { '1' } else { $null }
    $env:ECH_TACTICAL_SCALE = if ($PhysicalUnits) { "$PhysicalUnits" } else { $null }
    $env:ECH_FREE_PLAY_OPPONENT = $null
    $env:ECH_FREE_PLAY_SIDE = $null
    $env:ECH_STRATEGIC_WIDTH = '1920'
    foreach ($case in $Cases) {
        $blockers = @('cargo','rustc',[IO.Path]::GetFileNameWithoutExtension($exePath))
        if (!$AllowOtherGame) { $blockers += 'ech_app' }
        if (Get-Process -Name $blockers -ErrorAction SilentlyContinue | Where-Object {
            !($AllowOtherGame -and $_.ProcessName -eq 'cargo' -and $_.Id -in $IdleLauncherIds)
        }) {
            throw 'Competing build or game process is running.'
        }
        $casePath = (New-Item -ItemType Directory -Path (Join-Path $outputPath $case)).FullName
        $env:ECH_SAVE_DIRECTORY = (New-Item -ItemType Directory -Path (Join-Path $casePath 'saves')).FullName
        $env:ECH_HUD_PREFS_DIRECTORY = (New-Item -ItemType Directory -Path (Join-Path $casePath 'prefs')).FullName
        $env:ECH_TIMING_CAPTURE = $casePath
        $env:ECH_TIMING_AUTOSTART = '1'
        $env:ECH_TIMING_RENDER_DIAGNOSTICS = if ($RenderDiagnostics) { '1' } else { $null }
        $env:ECH_ROOM_FIXED_BENCH = if ($case -eq 'battle') { $null } else { '1' }
        $env:ECH_STACK_BATTLE_PROBE = if ($case -eq 'battle') { $casePath } else { $null }
        $env:ECH_FRONTAGE_REVIEW = if ($case -in 'milan','dual') { $case } else { $null }
        $arguments = if ($case -eq 'battle' -or $PhysicalUnits) { @('--scenario=original') } else { @('--scenario=free-play') }
        $startUtc = [DateTime]::UtcNow
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        $worker = Start-Process -FilePath $exePath -ArgumentList $arguments -WindowStyle Hidden -PassThru `
            -RedirectStandardOutput (Join-Path $casePath 'stdout.log') -RedirectStandardError (Join-Path $casePath 'stderr.log')
        $samples = 0
        $timeline = [System.Collections.Generic.List[object]]::new()
        $peakWorking = 0L
        $sampledWorking = 0L
        $privateBytes = 0L
        $cpuMilliseconds = 0.0
        try {
            $null = $worker.Handle
            do {
                try {
                    $worker.Refresh()
                    $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                    $sampledWorking = [Math]::Max($sampledWorking, $worker.WorkingSet64)
                    $privateBytes = [Math]::Max($privateBytes, $worker.PrivateMemorySize64)
                    $cpuMilliseconds = [Math]::Max($cpuMilliseconds, $worker.TotalProcessorTime.TotalMilliseconds)
                    if ($SampleTimeline) {
                        $timeline.Add([pscustomobject]@{
                            unixMillis = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                            elapsedMilliseconds = $clock.ElapsedMilliseconds
                            workingBytes = $worker.WorkingSet64
                            privateBytes = $worker.PrivateMemorySize64
                        })
                    }
                    $samples++
                } catch { if (!$worker.HasExited) { throw } }
                if ($ScaleViews -and $privateBytes -gt 10GB) { throw 'Scale capture exceeded 10 GiB private bytes.' }
                if ($clock.Elapsed.TotalMinutes -gt 5) { throw "$case exceeded five minutes." }
            } until ($worker.WaitForExit(20))
            $worker.WaitForExit()
            if ($worker.ExitCode -ne 0) { throw "$case exited $($worker.ExitCode). See $casePath." }
            if ($samples -eq 0) { throw "$case received no process samples." }
            if ($PhysicalUnits) {
                $capture = @(Get-ChildItem -LiteralPath $casePath -Filter 'ech-*.txt')
                if ($capture.Count -ne 1 -or !(Select-String -LiteralPath $capture[0].FullName -Pattern "^units=$PhysicalUnits$")) {
                    throw "Timing capture does not contain the requested roster of $PhysicalUnits units."
                }
                if ($ScaleScreenshots) {
                    $proof = @(Get-ChildItem -LiteralPath $casePath -Filter 'proof-*.ppm' | Where-Object { $_.LastWriteTimeUtc -ge $startUtc -and $_.Length -gt 0 })
                    if ($proof.Count -ne 8) { throw "Expected eight native proof images. See $casePath." }
                }
                $frames = Import-Csv -LiteralPath ([IO.Path]::ChangeExtension($capture[0].FullName, '.csv'))
                $expectedFrames = if ($Scalability) { 900 } else { 600 }
                $expectedTicks = if ($Scalability) { 368 } else { 240 }
                if ($frames.Count -ne $expectedFrames -or ($frames | Measure-Object -Property ticks -Sum).Sum -ne $expectedTicks) {
                    throw "Incomplete fixed-frame capture for $PhysicalUnits units."
                }
            }
            $memoryRows.Add([pscustomobject]@{
                case = $case; elapsedMilliseconds = $clock.Elapsed.TotalMilliseconds; samples = $samples;
                cpuMilliseconds = $cpuMilliseconds; peakWorkingBytes = $peakWorking;
                sampledWorkingBytes = $sampledWorking; sampledPrivateBytes = $privateBytes
            })
            Write-Output "$case completed"
        } finally {
            if (!$worker.HasExited) { $worker.Kill(); $worker.WaitForExit() }
            $worker.Dispose()
            if ($SampleTimeline) {
                $timeline | Export-Csv -NoTypeInformation -LiteralPath (Join-Path $casePath 'memory-timeline.csv')
                if ($case -eq 'battle') {
                    # Capture follows each warm-up. Keep the approximate marker
                    # time so samples can be compared inside the running phase.
                    Get-ChildItem -LiteralPath $casePath -Filter '*.ppm' | ForEach-Object {
                        [pscustomobject]@{
                            scene = $_.BaseName
                            elapsedMilliseconds = [long]($_.CreationTimeUtc - $startUtc).TotalMilliseconds
                        }
                    } | Export-Csv -NoTypeInformation -LiteralPath (Join-Path $casePath 'capture-times.csv')
                }
            }
            $memoryRows | Export-Csv -NoTypeInformation -LiteralPath (Join-Path $outputPath 'memory.csv')
        }
    }
} finally {
    foreach ($key in $keys) { [Environment]::SetEnvironmentVariable($key, $environment[$key], 'Process') }
}
