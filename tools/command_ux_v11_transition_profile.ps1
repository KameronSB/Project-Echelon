# Run identical release transition and mixed-march workers in a quiet ABBA window.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $ReferenceExecutable,
    [Parameter(Mandatory)] [string] $CandidateExecutable,
    [string] $ReferenceMixedExecutable,
    [string] $CandidateMixedExecutable,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [string] $MapDirectory,
    [int] $Repeats = 3
)
$ErrorActionPreference = 'Stop'
$reference = (Resolve-Path -LiteralPath $ReferenceExecutable).Path
$candidate = (Resolve-Path -LiteralPath $CandidateExecutable).Path
if ([bool]$ReferenceMixedExecutable -ne [bool]$CandidateMixedExecutable) { throw 'Supply both mixed-march workers or neither.' }
if ($ReferenceMixedExecutable) {
    $referenceMixed = (Resolve-Path -LiteralPath $ReferenceMixedExecutable).Path
    $candidateMixed = (Resolve-Path -LiteralPath $CandidateMixedExecutable).Path
}
$output = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
$previousAssets = $env:ECH_V3_ASSET_DIR
$env:ECH_V3_ASSET_DIR = (Resolve-Path -LiteralPath $MapDirectory).Path
$records = [System.Collections.Generic.List[object]]::new()
function Invoke-Worker([string]$name, [string]$exe, [string[]]$arguments) {
    $worker = Start-Process -FilePath $exe -ArgumentList $arguments -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $output "$name.log") -RedirectStandardError (Join-Path $output "$name.err")
    $peakWorking = 0L
    $private = 0L
    $cpu = 0.0
    $count = 0
    try {
        $null = $worker.Handle
        do {
            try {
                $worker.Refresh()
                $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                $private = [Math]::Max($private, $worker.PrivateMemorySize64)
                $cpu = [Math]::Max($cpu, $worker.TotalProcessorTime.TotalMilliseconds)
                $count++
            } catch { if (!$worker.HasExited) { throw } }
        } until ($worker.WaitForExit(20))
        $worker.WaitForExit()
        if ($worker.ExitCode -ne 0) { throw "$name failed ($($worker.ExitCode)). Inspect $output/$name.err" }
        $records.Add([pscustomobject]@{ worker = $name; executable_sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash; peak_working_set_bytes = $peakWorking; sampled_private_bytes = $private; sampled_cpu_ms = $cpu; samples = $count })
        Write-Output "$name completed"
    } finally {
        $worker.Dispose()
        $records | Export-Csv -LiteralPath (Join-Path $output 'process.csv') -NoTypeInformation
    }
}
try {
    foreach ($name in @('reference-a','candidate-a','candidate-b','reference-b')) {
        $exe = if ($name.StartsWith('reference')) { $reference } else { $candidate }
        Invoke-Worker $name $exe @(('"{0}"' -f (Join-Path $output "$name.json")), "$Repeats")
        if ($ReferenceMixedExecutable) {
            $exe = if ($name.StartsWith('reference')) { $referenceMixed } else { $candidateMixed }
            Invoke-Worker "mixed-$name" $exe @('--divisions=200','--total-divisions=2000','--player','--trace',"--repeats=$Repeats", ('--output="{0}"' -f (Join-Path $output "mixed-$name.json")))
        }
    }
} finally { $env:ECH_V3_ASSET_DIR = $previousAssets }
