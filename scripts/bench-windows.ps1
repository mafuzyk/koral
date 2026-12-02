[CmdletBinding()]
param(
    [string]$BinDir = "target/x86_64-pc-windows-msvc/release",
    [string]$Output = "target/bench/windows.json",
    [ValidateRange(1,20)][int]$Runs = 3,
    [ValidateRange(100,5000)][int]$Lines = 2000,
    [ValidateRange(1,100)][int]$Batches = 1,
    [ValidateRange(2,60)][int]$IdleSeconds = 2,
    [switch]$ProfileFrames
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
Push-Location $repo
$saved = @{}
foreach ($key in @('APPDATA','LOCALAPPDATA','KORAL_SHELL','KORAL_SOCKET','KORAL_FRAME_LOG','KORAL_FRAME_LOG_ALL')) {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key,'Process')
}
try {
    $bin = (Resolve-Path $BinDir).Path
    $cli = Join-Path $bin 'koral.exe'
    $gui = Join-Path $bin 'koral-gui.exe'
    $out = [IO.Path]::GetFullPath((Join-Path $repo $Output))
    New-Item -ItemType Directory -Force (Split-Path $out -Parent) | Out-Null
    Remove-Item -LiteralPath $out -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $out) { throw 'Cannot clear stale benchmark result' }
    $temp = Join-Path (Split-Path $out -Parent) ("profile-"+[Guid]::NewGuid())
    $env:KORAL_SHELL = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    Remove-Item Env:KORAL_SOCKET -ErrorAction SilentlyContinue
    function Invoke-Ctl([string]$pipe,[string[]]$arguments) {
        $response = & $cli ctl --socket $pipe @arguments
        if ($LASTEXITCODE -ne 0) { throw "IPC request failed: $arguments" }
        return $response
    }
    function Wait-Block([string]$pipe,[string]$marker,[int]$deadlineSeconds=15) {
        $until = [DateTime]::UtcNow.AddSeconds($deadlineSeconds)
        do {
            $blocks = (Invoke-Ctl $pipe @('list-blocks','--json') | ConvertFrom-Json).blocks
            $block = $blocks | Where-Object { $_.command -like "*$marker*" -and $null -ne $_.status } | Select-Object -Last 1
            if ($block) {
                if ($block.status -ne 0) { throw "Workload exit code $($block.status)" }
                return $block
            }
            Start-Sleep -Milliseconds 25
        } while ([DateTime]::UtcNow -lt $until)
        throw "No completed command block for $marker"
    }
    $results = @()
    Remove-Item Env:KORAL_FRAME_LOG,Env:KORAL_FRAME_LOG_ALL -ErrorAction SilentlyContinue
    for ($i=1;$i -le $Runs;$i++) {
        $env:APPDATA = Join-Path $temp "run-$i\roaming"
        $env:LOCALAPPDATA = Join-Path $temp "run-$i\local"
        New-Item -ItemType Directory -Force $env:APPDATA,$env:LOCALAPPDATA | Out-Null
        if ($ProfileFrames) {
            $env:KORAL_FRAME_LOG = Join-Path (Split-Path $out -Parent) ("frames-"+[Guid]::NewGuid()+".log")
            $env:KORAL_FRAME_LOG_ALL = '1'
        }
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $gui -ArgumentList '--title','Koral-benchmark' -PassThru
        $null = $p.Handle
        $pipe = "\\.\pipe\koral-$($p.Id)"
        try {
            do {
                if ($p.HasExited) { throw "Koral exited during startup" }
                $reply = & $cli ctl --socket $pipe list --json 2>$null
                if ($LASTEXITCODE -eq 0) { break }
                Start-Sleep -Milliseconds 25
            } while ($timer.Elapsed.TotalSeconds -lt 20)
            if ($LASTEXITCODE -ne 0) { throw "Startup timed out" }
            $ipcReady = $timer.Elapsed.TotalMilliseconds
            # First successful command proves shell interaction, not just IPC listener readiness.
            Invoke-Ctl $pipe @('send-text',("Write-Output ('KORAL_'+'READY_$i')" + [char]13)) | Out-Null
            $block = Wait-Block $pipe "READY_$i"
            $shellReady = $timer.Elapsed.TotalMilliseconds
            $data = Invoke-Ctl $pipe @('get-block-output','--block',("$($block.id)"),'--json') | ConvertFrom-Json
            if ($data.output -notmatch "KORAL_READY_$i") { throw "First output mismatch" }
            $p.Refresh()
            $cpu0 = $p.TotalProcessorTime.TotalMilliseconds
            $idleTimer = [Diagnostics.Stopwatch]::StartNew()
            Start-Sleep -Seconds 2
            $p.Refresh()
            $idleTimer.Stop()
            $cpu = ($p.TotalProcessorTime.TotalMilliseconds-$cpu0)/$idleTimer.Elapsed.TotalMilliseconds*100
            $working = $p.WorkingSet64
            $private = $p.PrivateMemorySize64
            $batchResults = @()
            $work = [Diagnostics.Stopwatch]::StartNew()
            for ($batch=1;$batch -le $Batches;$batch++) {
                $marker = "KORAL_BENCH_END_"+$i+'_'+$batch
                $command = 'for ($n=0; $n -lt '+$Lines+'; $n++) { [Console]::WriteLine((''x''*79)) }; Write-Output ('''+$marker+''')'
                $batchTimer = [Diagnostics.Stopwatch]::StartNew()
                Invoke-Ctl $pipe @('send-text',($command+[char]13)) | Out-Null
                $block = Wait-Block $pipe $marker 45
                $data = Invoke-Ctl $pipe @('get-block-output','--block',("$($block.id)"),'--json') | ConvertFrom-Json
                $batchTimer.Stop()
                if ($data.output -notmatch $marker) { throw "Workload completion marker absent from captured output" }
                $p.Refresh()
                $batchResults += [ordered]@{
                    batch=$batch; elapsedMs=[Math]::Round($batchTimer.Elapsed.TotalMilliseconds,2)
                    workingSetBytes=$p.WorkingSet64; privateBytes=$p.PrivateMemorySize64
                    processCpuMs=$p.TotalProcessorTime.TotalMilliseconds
                }
            }
            $work.Stop()
            $p.Refresh()
            $row = [ordered]@{
                run=$i; ipcReadyMs=[Math]::Round($ipcReady,2); firstCommandMs=[Math]::Round($shellReady,2)
                workloadMs=[Math]::Round($work.Elapsed.TotalMilliseconds,2)
                generatedLines=$Lines*$Batches; idleCpuPercentOneCore=[Math]::Round($cpu,3)
                idleWorkingSetBytes=$working; idlePrivateBytes=$private
                postWorkloadWorkingSetBytes=$p.WorkingSet64; postWorkloadPrivateBytes=$p.PrivateMemorySize64
                batches=$batchResults
            }
            Start-Sleep -Seconds $IdleSeconds
            $p.Refresh()
            $row.retainedWorkingSetBytes=$p.WorkingSet64
            $row.retainedPrivateBytes=$p.PrivateMemorySize64
            if ($ProfileFrames) {
                $row.frameLog = [IO.Path]::GetFileName($env:KORAL_FRAME_LOG)
                $row.gpuMemory = $null
                try {
                    $gpu = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -ErrorAction Stop | Where-Object Name -like "pid_$($p.Id)_*")
                    if ($gpu.Count -gt 0) {
                        $row.gpuMemory = @{
                            dedicatedBytes=($gpu | Measure-Object DedicatedUsage -Sum).Sum
                            sharedBytes=($gpu | Measure-Object SharedUsage -Sum).Sum
                        }
                    }
                } catch { $row.gpuMemory = $null }
            }
            $results += $row
        } finally {
            if ($p.HasExited) { throw 'Benchmark GUI exited before requested shutdown' }
            if (!$p.CloseMainWindow() -or !$p.WaitForExit(5000)) {
                if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
                throw "Koral did not close within 5 seconds"
            }
            if ($p.ExitCode -ne 0) { throw "Koral shutdown failed: $($p.ExitCode)" }
        }
    }
    if ($ProfileFrames) {
        foreach ($row in $results) {
            $logPath = Join-Path (Split-Path $out -Parent) $row.frameLog
            if (!(Test-Path -LiteralPath $logPath)) { throw "Missing frame trace $logPath" }
            $timestamps = New-Object 'System.Collections.Generic.List[long]'
            $frames = @(Get-Content -LiteralPath $logPath | ForEach-Object {
                if ($_ -match '^frame ([0-9.]+)ms .*timestamp_us=(\d+)$') {
                    $timestamps.Add([long]$Matches[2])
                    [double]::Parse($Matches[1],[Globalization.CultureInfo]::InvariantCulture)
                }
            } | Sort-Object)
            if ($frames.Count -eq 0) { throw "No frame samples in $logPath" }
            $row.frameSamples = $frames.Count
            $row.frameCostP50Ms = $frames[[Math]::Max(0,[Math]::Ceiling($frames.Count*0.50)-1)]
            $row.frameCostP95Ms = $frames[[Math]::Max(0,[Math]::Ceiling($frames.Count*0.95)-1)]
            $row.frameCostMaxMs = $frames[-1]
            # Intervals include deliberate idle pauses, not monitor presentation.
            $intervals = @(for ($t=1;$t -lt $timestamps.Count;$t++) { ($timestamps[$t]-$timestamps[$t-1])/1000.0 })
            $row.frameTraceIntervalsMs=$intervals
        }
    }
    $meta = [ordered]@{
        version=(& $cli --version)
        exeSha256=(Get-FileHash $gui -Algorithm SHA256).Hash
        os=[Environment]::OSVersion.VersionString
        processor=(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
        logicalProcessors=[Environment]::ProcessorCount
        gpu=@(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion)
        shell=$env:KORAL_SHELL
        profile='new isolated AppData and LocalAppData per run; OS filesystem cache not flushed'
        frameInstrumentation=[bool]$ProfileFrames
        batchesPerRun=$Batches
        retentionIdleSeconds=$IdleSeconds
        semantics='IPC readiness, completed command (not frame presentation), PowerShell generated output and block capture, idle process CPU and memory; not raw PTY throughput or input-to-photon latency'
        results=$results
    }
    [IO.File]::WriteAllText($out,($meta | ConvertTo-Json -Depth 7),(New-Object Text.UTF8Encoding($false)))
    $results | Format-Table
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key],'Process') }
    Pop-Location
}
