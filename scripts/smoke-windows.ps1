[CmdletBinding()]
param(
    [string]$BinDir = 'target/x86_64-pc-windows-msvc/release',
    [string]$EvidenceDir = 'target/gui-smoke',
    [string]$Shell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe",
    [string]$PreservationProfile,
    [switch]$RequireExistingSession,
    [switch]$KeepWindow,
    [ValidateRange(100,60000)][int]$ShutdownTimeoutMs = 5000
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\smoke-process.ps1"
$repo = Split-Path $PSScriptRoot -Parent
Push-Location $repo
$saved = @{}
foreach ($key in @('APPDATA','LOCALAPPDATA','KORAL_SOCKET','KORAL_SHELL')) {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key,'Process')
}
$window = $null
$watcher = $null
$success = $false
$result = $null
$resultPath = $null
try {
    $evidence = [IO.Path]::GetFullPath((Join-Path $repo $EvidenceDir))
    New-Item -ItemType Directory -Force $evidence | Out-Null
    $resultPath = Join-Path $evidence 'result.json'
    # A failed rerun must not leave a previous PASS behind.
    Remove-Item -LiteralPath $resultPath -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $resultPath) { throw 'Cannot remove stale smoke result' }
    $bin = (Resolve-Path -LiteralPath $BinDir).Path
    $cli = Join-Path $bin 'koral.exe'
    $gui = Join-Path $bin 'koral-gui.exe'
    if ($RequireExistingSession -and !$PreservationProfile) { throw 'RequireExistingSession needs an explicit isolated profile' }
    $profile = if ($PreservationProfile) { [IO.Path]::GetFullPath($PreservationProfile) } else { Join-Path $evidence ("profile-"+[Guid]::NewGuid()) }
    if ($PreservationProfile) {
        # Only the installer fixture is allowed to reuse an explicitly seeded
        # profile, never the current user's actual AppData directories.
        $fixtureRoot=[IO.Path]::GetFullPath((Split-Path $evidence -Parent))
        if (!$profile.StartsWith($fixtureRoot+[IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) { throw 'Preservation profile must be inside installer evidence root' }
    }
    $env:APPDATA = Join-Path $profile 'roaming'
    $env:LOCALAPPDATA = Join-Path $profile 'local'
    New-Item -ItemType Directory -Force $env:APPDATA,$env:LOCALAPPDATA | Out-Null
    $env:KORAL_SHELL = (Resolve-Path $Shell).Path
    Remove-Item Env:KORAL_SOCKET -ErrorAction SilentlyContinue
    $window = Start-Process -FilePath $gui -ArgumentList '--title','Koral-smoke' -PassThru
    $null = $window.Handle
    $pipe = "\\.\pipe\koral-$($window.Id)"
    $env:KORAL_SOCKET = $pipe
    function Ctl([string[]]$arguments) {
        $response = & $cli ctl --socket $pipe @arguments
        if ($LASTEXITCODE -ne 0) { throw "ctl failed: $arguments" }
        return $response
    }
    function Model { return (Ctl @('list','--json') | ConvertFrom-Json) }
    function Wait-Block([string]$marker,[int]$status) {
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        do {
            $blocks = (Ctl @('list-blocks','--json') | ConvertFrom-Json).blocks
            $found = $blocks | Where-Object { $_.command -like "*$marker*" -and $null -ne $_.status } | Select-Object -Last 1
            if ($found) {
                if ($found.status -ne $status) { throw "Unexpected command status $($found.status), expected $status" }
                return $found
            }
            Start-Sleep -Milliseconds 50
        } while ([DateTime]::UtcNow -lt $deadline)
        throw "Missing command block $marker"
    }
    function Send-Command([string]$command) { Ctl @('send-text',($command+[char]13)) | Out-Null }
    $until = [DateTime]::UtcNow.AddSeconds(20)
    do {
        if ($window.HasExited) { throw 'GUI exited before IPC readiness' }
        $ready = & $cli ctl --socket $pipe list --json 2>$null
        if ($LASTEXITCODE -eq 0) { break }
        Start-Sleep -Milliseconds 50
    } while ([DateTime]::UtcNow -lt $until)
    if ($LASTEXITCODE -ne 0) { throw 'IPC readiness timeout' }
    if ($RequireExistingSession) {
        if ((Ctl @('list-sessions','--json') | ConvertFrom-Json).sessions -notcontains 'smoke') { throw 'Saved session was not preserved across upgrade' }
        Ctl @('restore-session','smoke') | Out-Null
        $preserved=Model
        if ($preserved.tabs.Count -ne 2 -or $preserved.tabs[-1].panes.Count -ne 2) { throw 'Preserved session cannot be restored' }
        Ctl @('close-tab') | Out-Null
        if ((Model).tabs.Count -ne 1) { throw 'Cannot close preserved fixture tab' }
    }
    $watchFile = Join-Path $evidence 'events.ndjson'
    $watcher = Start-Process -FilePath $cli -ArgumentList @('ctl','--socket',$pipe,'watch','--json') -RedirectStandardOutput $watchFile -RedirectStandardError (Join-Path $evidence 'watch.stderr.log') -PassThru
    $null = $watcher.Handle
    Start-Sleep -Milliseconds 300
    Send-Command "Write-Output ('KORAL_SMOKE_'+'FIRST')"
    $first = Wait-Block 'SMOKE_' 0
    Send-Command "Write-Output ('KORAL_SMOKE_'+'SECOND')"
    $second = Wait-Block 'SECOND' 0
    $one = Ctl @('get-block-output','--block',"$($first.id)",'--json') | ConvertFrom-Json
    $two = Ctl @('get-block-output','--block',"$($second.id)",'--json') | ConvertFrom-Json
    if ($one.output -notmatch 'KORAL_SMOKE_FIRST' -or $two.output -notmatch 'KORAL_SMOKE_SECOND') { throw 'Structured output mismatch' }
    $diff = & $cli diff-blocks "@$($first.id)" "@$($second.id)"
    $diffText = $diff -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0 -or $diffText -notmatch 'KORAL_SMOKE_FIRST' -or $diffText -notmatch 'KORAL_SMOKE_SECOND') { throw 'Block diff failed' }
    Send-Command 'cmd.exe /d /c exit 7'
    $failure = Wait-Block 'exit 7' 7
    $errBlock = Ctl @('get-block-output','--block','@err','--json') | ConvertFrom-Json
    if ($errBlock.block_id -ne $failure.id) { throw 'Last failed block selector failed' }
    $eventDeadline = [DateTime]::UtcNow.AddSeconds(5)
    do {
        $events = @(Get-Content $watchFile -ErrorAction SilentlyContinue)
        if ($events.Count -ge 2) { break }
        Start-Sleep -Milliseconds 50
    } while ([DateTime]::UtcNow -lt $eventDeadline)
    if ($watcher.HasExited -or $events.Count -lt 2) { throw 'IPC watch did not stream events' }
    foreach ($event in $events) { $event | ConvertFrom-Json | Out-Null }
    Ctl @('split','right') | Out-Null
    $split = Model
    if ($split.tabs[0].panes.Count -ne 2) { throw 'Split did not create a second pane' }
    Ctl @('save-session','smoke') | Out-Null
    if ((Ctl @('list-sessions','--json') | ConvertFrom-Json).sessions -notcontains 'smoke') { throw 'Session save failed' }
    Ctl @('close-pane') | Out-Null
    if ((Model).tabs[0].panes.Count -ne 1) { throw 'Pane close failed' }
    Ctl @('restore-session','smoke') | Out-Null
    $restored = Model
    if ($restored.tabs.Count -ne 2 -or $restored.tabs[0].panes.Count -ne 1 -or $restored.tabs[1].panes.Count -ne 2 -or !$restored.tabs[1].active) { throw 'Session restore did not append and activate the saved split' }
    Ctl @('new-tab','--title','CMD','-e',"$env:SystemRoot\System32\cmd.exe") | Out-Null
    if ((Model).tabs.Count -ne 3) { throw 'CMD tab creation failed' }
    Send-Command 'echo KORAL_CMD_SMOKE'
    Ctl @('open-settings') | Out-Null
    $settings = Model
    if ($settings.tabs[-1].kind -ne 'settings') { throw 'Settings did not open' }
    $result = [ordered]@{
        result='PENDING_SHUTDOWN'; pid=$window.Id; shell=$env:KORAL_SHELL
        first=$one; second=$two; failedStatus=$failure.status; diff=$diffText
        eventCount=$events.Count; split=$split; restored=$restored; final=$settings
        executableSha256=(Get-FileHash $gui -Algorithm SHA256).Hash
        preservedSessionRestored=[bool]$RequireExistingSession
        notes='Actual GUI process and IPC clients. CMD tab created and input sent; visual confirmation is a separate gate. No clipboard mutation.'
    }
    $success = $true
} finally {
    $cleanupErrors = @()
    try {
        if ($window -and (!$KeepWindow -or !$success)) {
            Stop-SmokeGui $window $ShutdownTimeoutMs $success
        }
    } catch { $cleanupErrors += $_.ToString() }
    try {
        if ($watcher) {
            Stop-SmokeWatcher $watcher $ShutdownTimeoutMs ([bool]($KeepWindow -and $success)) $success
        }
    } catch { $cleanupErrors += $_.ToString() }
    try {
        foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key],'Process') }
    } finally { Pop-Location }
    if ($cleanupErrors.Count) { throw ($cleanupErrors -join '; ') }
}
if ($success) {
    Write-SmokeResult $result $resultPath ([bool]$KeepWindow)
    Get-Content -LiteralPath $resultPath
}
