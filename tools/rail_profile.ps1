# A fresh process per trial. Use only release executables from the same checkout.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Benchmark,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [string] $Executable,
    [string] $MapDirectory = (Join-Path $PSScriptRoot '..\assets\scenarios\northern_italy'),
    [ValidateSet(1000,5000,10000,20000)] [int[]] $Counts = @(1000,5000,10000,20000),
    [switch] $Reverse
)
$ErrorActionPreference = 'Stop'
$bench = (Resolve-Path -LiteralPath $Benchmark).Path
$benchHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $bench).Hash
$root = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName

function Invoke-RailSimulation([int]$Count, [string]$CaseName) {
    $blockers = @('cargo','rustc','ech_app',[IO.Path]::GetFileNameWithoutExtension($bench))
    if ($Executable) { $blockers += [IO.Path]::GetFileNameWithoutExtension($Executable) }
    if (Get-Process -Name $blockers -ErrorAction SilentlyContinue) {
        throw 'Competing build or game process is running.'
    }
    $folder = (New-Item -ItemType Directory -Path (Join-Path $root "$CaseName-$Count")).FullName
    $parameters = @{
        FilePath = $bench
        ArgumentList = @("$Count", $CaseName)
        WindowStyle = 'Hidden'
        RedirectStandardOutput = Join-Path $folder 'trace.json'
        RedirectStandardError = Join-Path $folder 'stderr.log'
        PassThru = $true
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $worker = Start-Process @parameters
    $samples = 0
    $peakWorking = 0L
    $sampledPrivate = 0L
    try {
        $null = $worker.Handle
        do {
            try {
                $worker.Refresh()
                $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                $sampledPrivate = [Math]::Max($sampledPrivate, $worker.PrivateMemorySize64)
                $samples++
            } catch { if (!$worker.HasExited) { throw } }
            if ($timer.Elapsed.TotalMinutes -gt 5) { throw "$folder exceeded five minutes" }
        } until ($worker.WaitForExit(5))
        $worker.WaitForExit()
        if ($worker.ExitCode -ne 0 -or $sampledPrivate -le 0) {
            throw "No successful simulation recording. See $folder\stderr.log"
        }
        [pscustomobject]@{
            executableSha256 = $benchHash
            processor = $env:PROCESSOR_IDENTIFIER
            samples = $samples
            peakWorkingBytes = $peakWorking
            sampledPrivateBytes = $sampledPrivate
            elapsedMs = $timer.ElapsedMilliseconds
        } | ConvertTo-Json | Set-Content -Encoding ascii -LiteralPath (Join-Path $folder 'memory.json')
    } finally {
        if (!$worker.HasExited) { $worker.Kill(); $worker.WaitForExit() }
        $worker.Dispose()
    }
}

$prior = $env:ECH_RAIL_SCALE
try {
    $cases = @('clear', 'interrupted')
    if ($Reverse) { [Array]::Reverse($cases); [Array]::Reverse($Counts) }
    foreach ($count in $Counts) {
        foreach ($caseName in $cases) {
            Invoke-RailSimulation $count $caseName
            Write-Output "Project Echelon $count $caseName finished"
        }
        if ($Executable) {
            $env:ECH_RAIL_SCALE = '1'
            $native = Join-Path $root "native-$count"
            if (Test-Path -LiteralPath $native) { throw "$native already exists" }
            & (Join-Path $PSScriptRoot 'command_ux_render_profile.ps1') -Executable $Executable -OutputDirectory $native -MapDirectory $MapDirectory -Cases manual -PhysicalUnits $count -Scalability
        }
    }
} finally {
    $env:ECH_RAIL_SCALE = $prior
}
