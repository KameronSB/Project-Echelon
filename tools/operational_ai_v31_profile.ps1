[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $BuildDirectory,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [string] $MapDirectory,
    [Parameter(Mandatory)] [string] $ProfileExecutable,
    [switch] $IncludeV31,
    [switch] $SkipExamples
)

$ErrorActionPreference = 'Stop'
$buildPath = (Resolve-Path -LiteralPath $BuildDirectory).Path
$profilePath = (Resolve-Path -LiteralPath $ProfileExecutable).Path
$mapPath = (Resolve-Path -LiteralPath $MapDirectory).Path
$outputPath = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
$previousAssets = $env:ECH_V3_ASSET_DIR
$previousOutput = $env:ECH_V31_PROFILE_OUTPUT
$previousCase = $env:ECH_V31_PROFILE_CASE
$memoryRows = [System.Collections.Generic.List[object]]::new()

function Invoke-ProfileWorker {
    param([string] $Name, [string] $Executable, [string[]] $WorkerArguments)

    $peakWorking = 0L
    $sampledWorking = 0L
    $private = 0L
    $samples = 0
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $worker = Start-Process -FilePath $Executable -ArgumentList $WorkerArguments `
        -RedirectStandardOutput (Join-Path $outputPath "$Name.log") `
        -RedirectStandardError (Join-Path $outputPath "$Name.err") `
        -WindowStyle Hidden -PassThru
    try {
        # Retain a Windows process handle so PowerShell can read the exit code
        # even after the worker is gone from the process table.
        $null = $worker.Handle
        do {
            try {
                $worker.Refresh()
                $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                $sampledWorking = [Math]::Max($sampledWorking, $worker.WorkingSet64)
                $private = [Math]::Max($private, $worker.PrivateMemorySize64)
                $samples++
            } catch {
                if (!$worker.HasExited) { throw }
            }
        } until ($worker.WaitForExit(20))
        $worker.WaitForExit()
        if ($worker.ExitCode -ne 0) {
            throw "$Name exited $($worker.ExitCode). See $outputPath."
        }
        if ($samples -eq 0) {
            throw "$Name completed without a memory sample."
        }
        $memoryRows.Add([pscustomobject]@{
            worker = $Name
            samples = $samples
            milliseconds = $timer.ElapsedMilliseconds
            peakWorkingBytes = $peakWorking
            sampledWorkingBytes = $sampledWorking
            sampledPrivateBytes = $private
        })
        Write-Output "$Name completed"
    } finally {
        $worker.Dispose()
        $memoryRows | Export-Csv -LiteralPath (Join-Path $outputPath 'memory.csv') -NoTypeInformation
    }
}

try {
    $env:ECH_V3_ASSET_DIR = $mapPath
    $env:ECH_V31_PROFILE_OUTPUT = $outputPath
    $env:ECH_V31_PROFILE_CASE = $null
    $testOptions = @('--ignored', '--nocapture', '--test-threads=1', '--exact')
    Invoke-ProfileWorker 'scenarios' $profilePath ($testOptions + 'state::frontage_profile::free_play_frontage_stage_profile')
    Invoke-ProfileWorker 'multi-front' $profilePath ($testOptions + 'state::frontage_profile::free_play_frontage_active_scaling')
    Invoke-ProfileWorker 'missions' $profilePath ($testOptions + 'state::frontage_profile::free_play_frontage_v3')
    Invoke-ProfileWorker 'synthetic-active' $profilePath ($testOptions + 'state::frontage_profile::scale::free_play_frontage_synthetic_scale')
    if ($IncludeV31) {
        Invoke-ProfileWorker 'policy4' $profilePath ($testOptions + 'state::frontage_profile::free_play_frontage_v31')
    }
    if (!$SkipExamples) {
        $examplesPath = Join-Path $buildPath 'release/examples'
        Invoke-ProfileWorker 'legacy' (Join-Path $examplesPath 'v3_playable_benchmark.exe') @(
            '--ticks=600', '--repeats=3', "`"--output=$outputPath/legacy`""
        )
        foreach ($name in 'intelligence_baseline', 'intelligence_benchmark') {
            Invoke-ProfileWorker $name (Join-Path $examplesPath "$name.exe") @("`"$outputPath/$name.json`"")
        }
    }
    $expected = 15
    if ($IncludeV31) { $expected += 2 }
    $actual = @(Get-ChildItem -LiteralPath $outputPath -Filter '*.digests').Count
    if ($actual -ne $expected) {
        throw "Expected $expected authority traces, found $actual in $outputPath."
    }
} finally {
    $env:ECH_V3_ASSET_DIR = $previousAssets
    $env:ECH_V31_PROFILE_OUTPUT = $previousOutput
    $env:ECH_V31_PROFILE_CASE = $previousCase
}
