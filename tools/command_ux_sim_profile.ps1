# Measure already-built release workers serially. Run in quiet windows using the
# same asset directory, binaries, workloads and arguments for each revision.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $ExampleDirectory,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [string] $MapDirectory,
    [string] $StageExecutable,
    [ValidateSet('all','fronts','march','congestion','intelligence','tactical','transfers')] [string] $RunSet = 'all',
    [int] $Repeats = 3,
    [int[]] $Sizes = @(1000,5000,10000,20000)
)
$ErrorActionPreference = 'Stop'
$examples = (Resolve-Path -LiteralPath $ExampleDirectory).Path
$output = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
$assets = (Resolve-Path -LiteralPath $MapDirectory).Path
$previousAssets = $env:ECH_V3_ASSET_DIR
$previousProfile = $env:ECH_V31_PROFILE_OUTPUT
$memory = [System.Collections.Generic.List[object]]::new()
function Invoke-SimWorker {
    param([string]$Name, [string]$Executable, [string[]]$Arguments)
    $worker = Start-Process -FilePath $Executable -ArgumentList $Arguments `
        -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput (Join-Path $output "$Name.log") `
        -RedirectStandardError (Join-Path $output "$Name.err")
    $peakWorking = 0L
    $sampledWorking = 0L
    $private = 0L
    $cpu = 0.0
    $count = 0
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $null = $worker.Handle
        do {
            try {
                $worker.Refresh()
                $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                $sampledWorking = [Math]::Max($sampledWorking, $worker.WorkingSet64)
                $private = [Math]::Max($private, $worker.PrivateMemorySize64)
                $cpu = [Math]::Max($cpu, $worker.TotalProcessorTime.TotalMilliseconds)
                $count++
            } catch { if (!$worker.HasExited) { throw } }
        } until ($worker.WaitForExit(20))
        $worker.WaitForExit()
        if ($worker.ExitCode -ne 0) {
            throw "$Name failed ($($worker.ExitCode)), see $output/$Name.err"
        }
        $memory.Add([pscustomobject]@{
            worker = $Name; elapsed_ms = $timer.Elapsed.TotalMilliseconds; sampled_cpu_ms = $cpu;
            peak_working_set_bytes = $peakWorking; sampled_working_set_bytes = $sampledWorking;
            sampled_private_bytes = $private; samples = $count
        })
        Write-Output "$Name completed"
    } finally {
        $worker.Dispose()
        $memory | Export-Csv -LiteralPath (Join-Path $output 'process.csv') -NoTypeInformation
    }
}
try {
    $env:ECH_V3_ASSET_DIR = $assets
    if ($RunSet -eq 'transfers') {
        foreach ($size in $Sizes) {
            $count = [Math]::Min(200, $size / 50)
            $label = "transfers-$size"
            Invoke-SimWorker $label (Join-Path $examples 'formation_movement_benchmark.exe') @("--divisions=$count", "--total-divisions=$($size / 10)", '--active-transfers', '--trace', '--ticks=280', "--repeats=$Repeats", ('--output="{0}"' -f (Join-Path $output "$label.json")))
        }
    }
    if ($RunSet -eq 'tactical') {
        foreach ($size in $Sizes) {
            $name = "tactical-$size"
            Invoke-SimWorker $name (Join-Path $examples 'tactical_formation_profile.exe') @("--count=$size","--repeats=$Repeats","--output=`"$(Join-Path $output "$name.json")`"")
        }
    }
    $env:ECH_V31_PROFILE_OUTPUT = (New-Item -ItemType Directory -Path (Join-Path $output 'fronts') -Force).FullName
    if ($RunSet -in @('all','fronts')) {
        if (!$StageExecutable) { throw 'Provide -StageExecutable for frontage profiles' }
        $stages = (Resolve-Path -LiteralPath $StageExecutable).Path
        foreach ($case in @('free_play_frontage_stage_profile','free_play_frontage_active_scaling','free_play_frontage_v3','free_play_frontage_v31','scale::free_play_frontage_synthetic_scale')) {
            Invoke-SimWorker ($case.Replace('::','-')) $stages @('--ignored','--nocapture','--test-threads=1','--exact',"state::frontage_profile::$case")
        }
    }
    if ($RunSet -in @('all','march')) {
        foreach ($size in $Sizes) {
            $count = [Math]::Min(200, $size / 10)
            $label = "march-$size"
            Invoke-SimWorker $label (Join-Path $examples 'formation_movement_benchmark.exe') @("--divisions=$count", "--total-divisions=$($size / 10)", '--player', '--trace', "--repeats=$Repeats", ('--output="{0}"' -f (Join-Path $output "$label.json")))
        }
        Invoke-SimWorker 'choke-2000' (Join-Path $examples 'formation_movement_benchmark.exe') @('--divisions=200','--player', '--trace','--shared-choke','--ticks=400',"--repeats=$Repeats", ('--output="{0}"' -f (Join-Path $output 'choke-2000.json')))
    }
    if ($RunSet -in @('all','congestion')) {
        foreach ($size in $Sizes) {
            $label = "congestion-$size"
            Invoke-SimWorker $label (Join-Path $examples 'command_ux_sim_congestion.exe') @("$size", ('"{0}"' -f (Join-Path $output "$label.json")), "$Repeats")
        }
    }
    if ($RunSet -in @('all','intelligence')) {
        foreach ($name in @('intelligence_baseline','intelligence_benchmark')) {
            Invoke-SimWorker $name (Join-Path $examples "$name.exe") @(('"{0}"' -f (Join-Path $output "$name.json")))
        }
    }
} finally {
    $env:ECH_V3_ASSET_DIR = $previousAssets
    $env:ECH_V31_PROFILE_OUTPUT = $previousProfile
}
