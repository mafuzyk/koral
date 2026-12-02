[CmdletBinding()]
param([string]$EvidenceDir='target/smoke-process-test')
$ErrorActionPreference='Stop'
. "$PSScriptRoot\smoke-process.ps1"
$repo=Split-Path $PSScriptRoot -Parent
$dir=[IO.Path]::GetFullPath((Join-Path $repo $EvidenceDir))
New-Item -ItemType Directory -Force $dir | Out-Null
$cases=@()
function Expect-Failure([scriptblock]$Body,[string]$Message) {
    $failed=$false
    try { & $Body } catch {
        if ($_.ToString() -notlike "*$Message*") { throw }
        $failed=$true
    }
    if (!$failed) { throw "Expected failure: $Message" }
}
function Start-Form([bool]$Hang) {
    $script='Add-Type -AssemblyName System.Windows.Forms; $f=New-Object Windows.Forms.Form; $f.Text="Koral smoke lifecycle fixture";'
    if ($Hang) { $script+=' $f.add_FormClosing({param($s,$e) $e.Cancel=$true});' }
    $script+=' [void]$f.ShowDialog(); exit 0'
    $encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($script))
    $p=Start-Process "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -ArgumentList '-NoProfile','-STA','-EncodedCommand',$encoded -RedirectStandardOutput (Join-Path $dir "form-$Hang.stdout.log") -RedirectStandardError (Join-Path $dir "form-$Hang.stderr.log") -PassThru
    $null=$p.Handle
    $until=[DateTime]::UtcNow.AddSeconds(10)
    do {
        $p.Refresh()
        if ($p.HasExited) { throw 'Form fixture exited early' }
        if ($p.MainWindowHandle -ne [IntPtr]::Zero -and $p.MainWindowTitle -eq 'Koral smoke lifecycle fixture') { return $p }
        Start-Sleep -Milliseconds 50
    } while ([DateTime]::UtcNow -lt $until)
    $p.Kill(); $p.WaitForExit()
    throw 'Form fixture did not become ready'
}
foreach ($hang in @($false,$true)) {
    $p=Start-Form $hang
    try {
        if ($hang) {
            Expect-Failure { Stop-SmokeGui $p 250 $true } 'GUI did not close gracefully'
            if (!$p.HasExited) { throw 'Hung fixture leaked' }
            $cases+='real window refuses WM_CLOSE: forced termination invalidates smoke'
        } else {
            Stop-SmokeGui $p 5000 $true
            if (!$p.HasExited -or $p.ExitCode -ne 0) { throw 'Graceful fixture shutdown failed' }
            $cases+='real window exits gracefully'
        }
    } finally { if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() } }
}
$p=Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 30' -PassThru
$null=$p.Handle
try {
    Expect-Failure { Stop-SmokeWatcher $p 100 $false $true } 'Watch client did not exit'
    if (!$p.HasExited) { throw 'Stalled watcher leaked' }
    $cases+='stalled watch process invalidates smoke'
} finally { if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() } }
# Full smoke must return nonzero and invalidate old PASS even on early failure.
$invalid=Join-Path $dir 'invalid-run'
New-Item -ItemType Directory -Force $invalid | Out-Null
'{"result":"PASS"}' | Set-Content (Join-Path $invalid 'result.json')
if (!$invalid.StartsWith($repo+'\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid evidence directory' }
$relative=$invalid.Substring($repo.Length+1)
$smoke=Start-Process powershell.exe -ArgumentList @('-NoProfile','-ExecutionPolicy','RemoteSigned','-File',"$PSScriptRoot\smoke-windows.ps1",'-BinDir','target/nonexistent-smoke-fixture','-EvidenceDir',$relative) -Wait -PassThru
if ($smoke.ExitCode -eq 0 -or (Test-Path (Join-Path $invalid 'result.json'))) { throw 'Failed smoke preserved stale PASS or returned success' }
$cases+='full smoke early failure returns nonzero, invalidates previous PASS'
$cases | Set-Content (Join-Path $dir 'cases.txt')
$cases
