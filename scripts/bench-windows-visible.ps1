[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$BinDir,
    [Parameter(Mandatory=$true)][string]$EvidenceDir,
    [ValidateRange(1,8)][int]$Samples=8,
    [switch]$IncludeWindowsTerminal
)
$ErrorActionPreference='Stop'
. "$PSScriptRoot\windows-ui-fixture.ps1"
. "$PSScriptRoot\smoke-process.ps1"
$bin=(Resolve-Path -LiteralPath $BinDir).Path
$evidence=[IO.Path]::GetFullPath($EvidenceDir)
New-Item -ItemType Directory -Force $evidence | Out-Null
$resultPath=Join-Path $evidence 'result.json'
Remove-Item -LiteralPath $resultPath -ErrorAction SilentlyContinue
$saved=@{}
foreach($key in 'APPDATA','LOCALAPPDATA','KORAL_SOCKET','KORAL_SHELL','WGPU_BACKEND'){
    $saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
}
$shell="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$colors=@(@(171,42,197),@(32,179,155),@(213,109,31),@(151,194,43),@(202,51,102),@(46,118,211),@(187,107,144),@(114,183,52))
$fixture=@'
$global:FixtureColors=@('171;42;197','32;179;155','213;109;31','151;194;43','202;51;102','46;118;211','187;107;144','114;183;52')
$global:FixtureIndex=0
function global:koralbench {
    $rgb=$global:FixtureColors[$global:FixtureIndex]
    $global:FixtureIndex++
    [Console]::WriteLine(([char]27)+'[48;2;'+$rgb+'m'+(' '*32)+([char]27)+'[0m')
}
Write-Output 'KORAL_VISIBLE_BENCH_READY'
'@
$encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($fixture))
$result=@()
function Wait-Window([scriptblock]$Find) {
    $deadline=[DateTime]::UtcNow.AddSeconds(15)
    do {
        $h=& $Find
        if($h -ne [IntPtr]::Zero){return $h}
        Start-Sleep -Milliseconds 50
    } while([DateTime]::UtcNow -lt $deadline)
    throw 'Fixture window not found'
}
function Run-Visual([string]$Name) {
    $marker='KoralVisibleFixture-'+[Guid]::NewGuid().ToString('N')
    $app=$null
    $hwnd=[IntPtr]::Zero
    $passed=$false
    $start=[Diagnostics.Stopwatch]::StartNew()
    try {
        if($Name -eq 'Koral'){
            $profile=Join-Path $evidence $marker
            $env:APPDATA=Join-Path $profile 'roaming'
            $env:LOCALAPPDATA=Join-Path $profile 'local'
            New-Item -ItemType Directory -Force "$env:APPDATA/koral",$env:LOCALAPPDATA | Out-Null
            [IO.File]::WriteAllText("$env:APPDATA/koral/koral.conf","opacity 1.0`nwindow_decorations on`n",[Text.UTF8Encoding]::new($false))
            Remove-Item Env:KORAL_SOCKET,Env:WGPU_BACKEND -ErrorAction SilentlyContinue
            $app=Start-Process -FilePath "$bin/koral-gui.exe" -ArgumentList "--title $marker -e `"$shell`" -NoLogo -NoProfile -NoExit -EncodedCommand $encoded" -PassThru
            $null=$app.Handle
            $hwnd=Wait-Window {[KoralNativeUi]::FindWindow([uint32]$app.Id)}
        } else {
            foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}
            $wt=(Get-Command wt.exe -ErrorAction Stop).Source
            if([KoralNativeUi]::FindTitle($marker) -ne [IntPtr]::Zero){throw 'Fixture title collision'}
            $null=Start-Process -FilePath $wt -ArgumentList "-w new new-tab --title $marker --suppressApplicationTitle `"$shell`" -NoLogo -NoProfile -NoExit -EncodedCommand $encoded" -PassThru
            $hwnd=Wait-Window {[KoralNativeUi]::FindTitle($marker)}
        }
        $windowReady=$start.Elapsed.TotalMilliseconds
        if([KoralNativeUi]::GetForegroundWindow() -ne $hwnd){$null=[KoralNativeUi]::SetForegroundWindow($hwnd)}
        Start-Sleep -Milliseconds 1800
        [KoralNativeUi]::Ensure($hwnd)
        $bounds=[KoralNativeUi]::Bounds($hwnd)
        $rows=@()
        for($i=0;$i -lt $Samples;$i++){
            [KoralNativeUi]::Text($hwnd,'koralbench')
            Start-Sleep -Milliseconds 180
            $c=$colors[$i]
            $timing=[KoralNativeUi]::VisibleLatency($hwnd,$c[0],$c[1],$c[2])
            $rows += [ordered]@{
                sample=$i+1; lastAbsentCaptureMs=$timing[0]; firstVisibleCaptureMs=$timing[1]
                detectionCompleteMs=$timing[2]; captureSamples=[int]$timing[3]; finalCaptureCostMs=$timing[4]
                rgb=$c
            }
            Start-Sleep -Milliseconds 250
        }
        $bmp=New-Object Drawing.Bitmap($bounds[2],$bounds[3])
        $graphics=[Drawing.Graphics]::FromImage($bmp)
        try {
            $graphics.CopyFromScreen($bounds[0],$bounds[1],0,0,$bmp.Size)
            [KoralNativeUi]::Ensure($hwnd)
            $bmp.Save((Join-Path $evidence "$Name.png"),[Drawing.Imaging.ImageFormat]::Png)
        } finally {$graphics.Dispose();$bmp.Dispose()}
        $times=@($rows | ForEach-Object firstVisibleCaptureMs | Sort-Object)
        $median=if($times.Count%2){$times[[int][Math]::Floor($times.Count/2)]}else{($times[$times.Count/2-1]+$times[$times.Count/2])/2}
        $passed=$true
        [ordered]@{
            terminal=$Name; windowReadyMs=$windowReady; clientSize=@($bounds[2],$bounds[3])
            dpi=[KoralNativeUi]::GetDpiForWindow($hwnd); medianVisibleMs=$median; samples=$rows
            shell=$shell; profile='PowerShell -NoProfile, identical encoded color fixture'
            executableSha256=$(if($Name -eq 'Koral'){(Get-FileHash "$bin/koral-gui.exe").Hash}else{$null})
        }
    } finally {
        if($Name -eq 'Koral' -and $app){Stop-SmokeGui $app 5000 $passed}
        elseif($hwnd -ne [IntPtr]::Zero -and [KoralNativeUi]::FindTitle($marker) -eq $hwnd){
            # Close only the uniquely named Windows Terminal window created above.
            [KoralNativeUi]::CloseWindow($hwnd)
            $deadline=[DateTime]::UtcNow.AddSeconds(5)
            while([KoralNativeUi]::FindTitle($marker) -eq $hwnd -and [DateTime]::UtcNow -lt $deadline){Start-Sleep -Milliseconds 100}
            if([KoralNativeUi]::FindTitle($marker) -eq $hwnd){throw 'Windows Terminal fixture did not close'}
        }
    }
}
try {
    $result+=Run-Visual 'Koral'
    if($IncludeWindowsTerminal){$result+=Run-Visual 'Windows Terminal'}
    [ordered]@{
        result='PASS'; measurements=$result
        metric='Time from injected Enter to first desktop capture containing the expected unique RGB output swatch; includes PowerShell execution and compositor/capture. Not photon latency, not internal frame cost.'
        limits='Real foreground window, user settings of Windows Terminal unchanged. No OS cold cache reset. Client dimensions and DPI recorded; compare only equivalent conditions.'
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $resultPath -Encoding UTF8
    Get-Content -LiteralPath $resultPath
} finally {
    foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}
}
