# Measure owned snapshot/codec/disk/restore phases and external process memory.
# Raw JSON, logs and real save bytes remain under ignored target/.
param(
    [string]$OutputDirectory = "target/save-load-v1/measurements",
    [string]$TestExecutable = ""
)
$ErrorActionPreference = "Stop"
$taskRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
Push-Location $taskRoot
try {
    $taskOutput = [IO.Path]::GetFullPath((Join-Path $taskRoot $OutputDirectory))
    New-Item -ItemType Directory -Path $taskOutput -Force | Out-Null
    if (-not $TestExecutable) {
        $taskBuild = & cargo test -p ech_sim --test save_load_process --no-run --message-format=json
        if ($LASTEXITCODE -ne 0) { throw "Measurement worker build failed" }
        $taskArtifacts = @($taskBuild | ForEach-Object {
            try { $_ | ConvertFrom-Json } catch { }
        } | Where-Object { $_.reason -eq "compiler-artifact" -and $_.target.name -eq "save_load_process" -and $_.executable })
        if ($taskArtifacts.Count -ne 1) { throw "Expected exactly one measurement test executable" }
        $TestExecutable = $taskArtifacts[0].executable
    }
    $taskSavedEnvironment = @{}
    foreach ($taskVariable in @("ECH_SAVE_PROCESS_PHASE", "ECH_SAVE_PROCESS_CASE", "ECH_SAVE_PROCESS_DIR")) {
        $taskSavedEnvironment[$taskVariable] = [Environment]::GetEnvironmentVariable($taskVariable, "Process")
    }
    try {
        $env:ECH_SAVE_PROCESS_PHASE = "measure"
        $env:ECH_SAVE_PROCESS_DIR = $taskOutput
        $taskMemory = @()
        foreach ($taskFixture in @("ordinary", "larger")) {
            $env:ECH_SAVE_PROCESS_CASE = $taskFixture
            $taskProcess = Start-Process -FilePath $TestExecutable -ArgumentList @("--exact", "save_load_process_worker", "--ignored", "--nocapture") -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $taskOutput "$taskFixture.stdout.log") -RedirectStandardError (Join-Path $taskOutput "$taskFixture.stderr.log")
            # Retain the Windows process handle before polling so ExitCode remains
            # available after a short worker exits.
            [void]$taskProcess.Handle
            $taskMaxPrivate = 0L
            $taskMaxWorking = 0L
            $taskPeakWorking = 0L
            while (-not $taskProcess.HasExited) {
                $taskProcess.Refresh()
                $taskMaxPrivate = [Math]::Max($taskMaxPrivate, $taskProcess.PrivateMemorySize64)
                $taskMaxWorking = [Math]::Max($taskMaxWorking, $taskProcess.WorkingSet64)
                $taskPeakWorking = [Math]::Max($taskPeakWorking, $taskProcess.PeakWorkingSet64)
                Start-Sleep -Milliseconds 10
            }
            $taskProcess.WaitForExit()
            if ($taskProcess.ExitCode -ne 0) { throw "$taskFixture measurement failed (exit $($taskProcess.ExitCode)); see worker logs" }
            $taskMemory += [PSCustomObject]@{
                fixture = $taskFixture
                peak_working_set_bytes = $taskPeakWorking
                sampled_working_set_bytes = $taskMaxWorking
                sampled_private_bytes = $taskMaxPrivate
                sample_interval_ms = 10
                measurement_scope = "whole worker: fixture, owned snapshot, encode, disk flush/read, decode, restore and continuation comparison"
            }
        }
        $taskMemory | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $taskOutput "process-memory.json") -Encoding UTF8
        $taskSummary = @()
        foreach ($taskFixture in @("ordinary", "larger")) {
            $taskData = Get-Content -LiteralPath (Join-Path $taskOutput "measure-$taskFixture.json") -Raw | ConvertFrom-Json
            foreach ($taskPhase in @("snapshot_ns", "encode_ns", "write_flush_ns", "read_ns", "decode_ns", "restore_ns", "idle_read_100_ns", "baseline_tick_ns", "restored_tick_ns", "file_bytes")) {
                $taskValues = @($taskData.samples | ForEach-Object { [double]$_.$taskPhase } | Sort-Object)
                $taskSummary += [PSCustomObject]@{
                    fixture = $taskFixture
                    units = $taskData.units
                    map_cells = $taskData.map_cells
                    profile = $taskData.profile
                    phase = $taskPhase
                    samples = $taskValues.Count
                    median = ($taskValues[5] + $taskValues[6]) / 2
                    p95 = $taskValues[[Math]::Ceiling($taskValues.Count * 0.95) - 1]
                    maximum = $taskValues[-1]
                    unit = if ($taskPhase -eq "file_bytes") { "bytes" } else { "nanoseconds" }
                }
            }
        }
        $taskSummary | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $taskOutput "phase-summary.json") -Encoding UTF8
        $taskSummary | Format-Table -AutoSize
        $taskMemory | Format-Table -AutoSize
    } finally {
        foreach ($taskVariable in $taskSavedEnvironment.Keys) {
            [Environment]::SetEnvironmentVariable($taskVariable, $taskSavedEnvironment[$taskVariable], "Process")
        }
    }
} finally {
    Pop-Location
}
