#!/usr/bin/env pwsh
[CmdletBinding()]
param(
    [int]$Cycles = 3,
    [int]$IdleSeconds = 10,
    [int]$ReleaseDelayMs = 1500,
    [ValidateSet('cycles', 'soak')]
    [string]$Mode = 'cycles',
    [int]$SoakMinutes = 60,
    [string]$ExePath = ''
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path $PSScriptRoot -Parent
if (-not $ExePath) {
    $ExePath = Join-Path $repoRoot 'target\release\packetboat-desktop.exe'
}
$ExePath = [System.IO.Path]::GetFullPath($ExePath)
if (-not (Test-Path -LiteralPath $ExePath)) {
    throw "Release executable not found: $ExePath. Run 'pnpm run build:desktop:check' first."
}
if (Get-CimInstance Win32_Process -Filter "Name='packetboat-desktop.exe'") {
    throw 'PacketBoat is already running. Close it before running the resource audit.'
}

$processEnvironment = @{
    PACKETBOAT_LOW_MEMORY_TRAY_DELAY_MS = [string]$ReleaseDelayMs
}

function Get-AppTree([int]$RootPid) {
    $all = @(Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name)
    $ids = [System.Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($RootPid)
    do {
        $added = $false
        foreach ($row in $all) {
            if ($ids.Contains([int]$row.ParentProcessId) -and -not $ids.Contains([int]$row.ProcessId)) {
                [void]$ids.Add([int]$row.ProcessId)
                $added = $true
            }
        }
    } while ($added)
    @($ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue } | Where-Object { $_ })
}

function Get-Metrics([int]$RootPid) {
    $procs = Get-AppTree $RootPid
    $webviews = @($procs | Where-Object ProcessName -eq 'msedgewebview2')
    [pscustomobject]@{
        Processes = $procs.Count
        WebViews = $webviews.Count
        WorkingSetMiB = [math]::Round((($procs | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 1)
        PrivateMiB = [math]::Round((($procs | Measure-Object PrivateMemorySize64 -Sum).Sum) / 1MB, 1)
        CpuSeconds = [math]::Round((($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum), 3)
    }
}

function Get-IdleCpu([int]$RootPid, [int]$Seconds) {
    $before = Get-Metrics $RootPid
    $started = Get-Date
    Start-Sleep -Seconds $Seconds
    $after = Get-Metrics $RootPid
    $elapsed = ((Get-Date) - $started).TotalSeconds
    $delta = $after.CpuSeconds - $before.CpuSeconds
    [pscustomobject]@{
        CpuSeconds = [math]::Round($delta, 3)
        SingleCorePercent = [math]::Round(($delta / $elapsed) * 100, 2)
        SystemPercent = [math]::Round(($delta / $elapsed / [Environment]::ProcessorCount) * 100, 3)
    }
}

function Wait-Until([scriptblock]$Condition, [int]$TimeoutSeconds, [string]$FailureMessage) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    do {
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 250
    } while ((Get-Date) -lt $deadline)
    throw $FailureMessage
}

function Start-Desktop {
    $process = Start-Process -FilePath $ExePath -PassThru -Environment $processEnvironment
    Wait-Until { (Get-Process -Id $process.Id -ErrorAction SilentlyContinue) } 15 'PacketBoat failed to start.'
    Wait-Until { @((Get-AppTree $process.Id) | Where-Object ProcessName -eq 'msedgewebview2').Count -gt 0 } 20 'WebView2 did not start.'
    Start-Sleep -Seconds 15
    $process
}

function Hide-Desktop($Process) {
    $live = Get-Process -Id $Process.Id -ErrorAction SilentlyContinue
    if (-not $live) { throw 'PacketBoat exited before hiding to tray.' }
    $live.Refresh()
    if (-not $live.CloseMainWindow()) {
        throw 'Could not send close-to-tray request to the recreated window.'
    }
    Wait-Until { (Get-Process -Id $Process.Id -ErrorAction SilentlyContinue) } 10 'PacketBoat exited instead of hiding to tray.'
}

function Show-Desktop($Process) {
    $second = Start-Process -FilePath $ExePath -PassThru -Environment $processEnvironment
    Wait-Until { $second.HasExited } 15 'Second instance did not hand off to the primary process.'
    Wait-Until { @((Get-AppTree $Process.Id) | Where-Object ProcessName -eq 'msedgewebview2').Count -gt 0 } 20 'WebView2 was not recreated.'
    Start-Sleep -Seconds 15
}

$root = $null
try {
    $root = Start-Desktop
    Write-Output "Root PID: $($root.Id)"
    Write-Output "Processor count: $([Environment]::ProcessorCount)"

    if ($Mode -eq 'soak') {
        $start = Get-Metrics $root.Id
        Write-Output "Soak start: $($start | ConvertTo-Json -Compress)"
        Start-Sleep -Seconds ($SoakMinutes * 60)
        $end = Get-Metrics $root.Id
        Write-Output "Soak end:   $($end | ConvertTo-Json -Compress)"
        Write-Output "Working set delta: $([math]::Round($end.WorkingSetMiB - $start.WorkingSetMiB, 1)) MiB"
        Write-Output "Private delta:     $([math]::Round($end.PrivateMiB - $start.PrivateMiB, 1)) MiB"
        return
    }

    $reports = for ($cycle = 1; $cycle -le $Cycles; $cycle++) {
        $visible = Get-Metrics $root.Id
        $cpu = Get-IdleCpu $root.Id $IdleSeconds
        Hide-Desktop $root
        Start-Sleep -Milliseconds ($ReleaseDelayMs + 500)
        try {
            Wait-Until {
                @((Get-AppTree $root.Id) | Where-Object ProcessName -eq 'msedgewebview2').Count -eq 0
            } 15 'WebView2 processes did not exit after the low-memory delay.'
        }
        catch {
            $diagnostic = Get-AppTree $root.Id
            Write-Host '--- low-memory release diagnostics ---'
            $diagnostic | Select-Object Id, ProcessName, MainWindowTitle, StartTime | Format-Table -AutoSize
            Write-Host "Cycle: $cycle; Root alive: $([bool](Get-Process -Id $root.Id -ErrorAction SilentlyContinue)); Title: $((Get-Process -Id $root.Id -ErrorAction SilentlyContinue).MainWindowTitle)"
            throw
        }
        $released = Get-Metrics $root.Id
        $releasedCpu = Get-IdleCpu $root.Id $IdleSeconds
        Show-Desktop $root
        $restored = Get-Metrics $root.Id

        [pscustomobject]@{
            Cycle = $cycle
            VisMiB = $visible.PrivateMiB
            RelMiB = $released.PrivateMiB
            RestMiB = $restored.PrivateMiB
            WVRel = $released.WebViews
            WVRest = $restored.WebViews
            VisCPU = $cpu.SingleCorePercent
            RelCPU = $releasedCpu.SingleCorePercent
        }
    }

    $reports | Format-Table -AutoSize
}
finally {
    # The script refuses to start when another instance exists, so any remaining
    # process here was launched by this audit and can be cleaned up safely.
    Get-Process -Name packetboat-desktop -ErrorAction SilentlyContinue |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}
