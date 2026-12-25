# Profile already-built release workers serially and record whole-process memory.
param(
    [Parameter(Mandatory = $true)]
    [string]$Executable,
    [Parameter(Mandatory = $true)]
    [string]$OutputDirectory,
    [int[]]$Divisions = @(1, 10, 50, 100, 200),
    [int]$TotalDivisions = 0,
    [int]$Repeats = 3,
    [switch]$Exact,
    [switch]$Player,
    [ValidateSet("march", "mass", "mixed", "choke", "interrupted", "combat", "loans", "shortage", "burst")][string]$Strategic,
    [switch]$Roles,
    [switch]$Artillery,
    [switch]$Support,
    [switch]$Templates,
    [switch]$Equipment,
    [switch]$SharedChoke,
    [ValidateSet("none", "legacy", "direct")][string]$Replacement = "none",
    [switch]$MassTransfers,
    [int]$Ticks = 280
)

$ErrorActionPreference = "Stop"
if ($Roles -and -not $Strategic) { throw "-Roles requires -Strategic" }
if ($Artillery -and -not $Strategic) { throw "-Artillery requires -Strategic" }
if ($Support -and -not $Strategic) { throw "-Support requires -Strategic" }
if ($Templates -and -not $Support) { throw "-Templates requires -Support" }
$benchmarkExe = (Resolve-Path -LiteralPath $Executable).ProviderPath
$benchmarkOutput = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
$memory = foreach ($count in $Divisions) {
    $label = if ($TotalDivisions -gt 0) { "$count-active-$TotalDivisions-total" } else { "$count-divisions" }
    if ($Strategic) { $label = "$Strategic-$label" }
    if ($Support) { $label = "support-$label" } elseif ($Artillery) { $label = "artillery-$label" } elseif ($Roles) { $label = "roles-$label" }
    if ($Templates) { $label = "templates-$label" }
    if ($Equipment) { $label = "equipment-$label" }
    $report = Join-Path $benchmarkOutput "$label.json"
    $workerArguments = @(
        "--divisions=$count", "--ticks=$Ticks", "--repeats=$Repeats", ('--output="{0}"' -f $report)
    )
    if ($TotalDivisions -gt 0) { $workerArguments += "--total-divisions=$TotalDivisions" }
    if ($Exact) { $workerArguments += "--exact" }
    if ($Player) { $workerArguments += "--player" }
    if ($Strategic) { $workerArguments += "--strategic=$Strategic" }
    if ($Roles) { $workerArguments += "--roles" }
    if ($Artillery) { $workerArguments += "--artillery" }
    if ($Support) { $workerArguments += "--support" }
    if ($Templates) { $workerArguments += "--templates" }
    if ($Equipment) { $workerArguments += "--equipment" }
    if ($SharedChoke) { $workerArguments += "--shared-choke" }
    if ($Replacement -ne "none") { $workerArguments += "--replace-$Replacement" }
    if ($MassTransfers) { $workerArguments += "--mass-transfers" }
    $worker = Start-Process -FilePath $benchmarkExe -ArgumentList $workerArguments `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput (
        Join-Path $benchmarkOutput "$label.stdout.log"
    ) -RedirectStandardError (
        Join-Path $benchmarkOutput "$label.stderr.log"
    )
    try {
        # Keep a Windows handle so ExitCode stays available after short runs.
        [void]$worker.Handle
        $peakWorking = 0L
        $sampledWorking = 0L
        $samples = 0
        do {
            try {
                $worker.Refresh()
                $peakWorking = [Math]::Max($peakWorking, $worker.PeakWorkingSet64)
                $sampledWorking = [Math]::Max($sampledWorking, $worker.WorkingSet64)
                $samples++
            } catch {
                if (-not $worker.HasExited) { throw }
            }
        } until ($worker.WaitForExit(10))
        $worker.WaitForExit()
        if ($worker.ExitCode -ne 0) {
            $diagnostic = Get-Content -LiteralPath (Join-Path $benchmarkOutput "$label.stderr.log") -Raw
            throw "$count-Division measurement exited $($worker.ExitCode): $diagnostic"
        }
        [PSCustomObject]@{
            divisions = $count
            total_divisions = if ($TotalDivisions -gt 0) { $TotalDivisions } else { $count }
            peak_working_set_bytes = $peakWorking
            sampled_working_set_bytes = $sampledWorking
            samples = $samples
            requested_sample_interval_ms = 10
            scope = "Whole worker, including fixture, reference trial, timed runs and verification"
        }
    } finally {
        $worker.Dispose()
    }
}
$memoryFile = if ($Strategic) { "$Strategic-process-memory.json" } else { "process-memory.json" }
if ($Support) { $memoryFile = "support-$memoryFile" } elseif ($Artillery) { $memoryFile = "artillery-$memoryFile" } elseif ($Roles) { $memoryFile = "roles-$memoryFile" }
if ($Templates) { $memoryFile = "templates-$memoryFile" }
if ($Equipment) { $memoryFile = "equipment-$memoryFile" }
ConvertTo-Json -InputObject @($memory) -Depth 4 |
    Set-Content -LiteralPath (Join-Path $benchmarkOutput $memoryFile) -Encoding UTF8
$memory | Format-Table -AutoSize
