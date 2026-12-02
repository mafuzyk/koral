# Requires an interactive desktop. Never sends input to a different foreground
# window, edits a user profile, or touches the system clipboard.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$BinDir,
    [Parameter(Mandatory=$true)][string]$EvidenceDir,
    [switch]$UseAlternateHorizontalBinding
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\smoke-process.ps1"
. "$PSScriptRoot\windows-ui-fixture.ps1"
$bin = (Resolve-Path -LiteralPath $BinDir).Path
$cli = Join-Path $bin 'koral.exe'
$gui = Join-Path $bin 'koral-gui.exe'
$evidence = [IO.Path]::GetFullPath($EvidenceDir)
New-Item -ItemType Directory -Force $evidence | Out-Null
$resultPath = Join-Path $evidence 'result.json'
Remove-Item -LiteralPath $resultPath -ErrorAction SilentlyContinue
$saved=@{}
foreach ($key in 'APPDATA','LOCALAPPDATA','KORAL_SOCKET','KORAL_SHELL') {
    $saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
}
$original = [KoralNativeUi]::GetForegroundWindow()
$window=$null
$hwnd=[IntPtr]::Zero
$success=$false
$failure=$null
try {
    $profile=Join-Path $evidence ("profile-"+[Guid]::NewGuid())
    $env:APPDATA=Join-Path $profile 'roaming'
    $env:LOCALAPPDATA=Join-Path $profile 'local'
    New-Item -ItemType Directory -Force $env:APPDATA,$env:LOCALAPPDATA | Out-Null
    $configDir=Join-Path $env:APPDATA 'koral'
    New-Item -ItemType Directory -Force $configDir | Out-Null
    # Do not capture unrelated windows through the default translucent surface.
    $fixtureConfig="opacity 1.0`nwindow_decorations on`n"
    if ($UseAlternateHorizontalBinding) { $fixtureConfig+="keybind ctrl+shift+j=split_right`n" }
    [IO.File]::WriteAllText((Join-Path $configDir 'koral.conf'),$fixtureConfig,[Text.UTF8Encoding]::new($false))
    $env:KORAL_SHELL="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    Remove-Item Env:KORAL_SOCKET -ErrorAction SilentlyContinue
    $window=Start-Process -FilePath $gui -ArgumentList '--title','Koral-UI-fixture' -RedirectStandardOutput (Join-Path $evidence 'gui.stdout.log') -RedirectStandardError (Join-Path $evidence 'gui.stderr.log') -PassThru
    $null=$window.Handle
    $pipe="\\.\pipe\koral-$($window.Id)"
    function Wait-Until([scriptblock]$Predicate,[string]$Message) {
        $deadline=[DateTime]::UtcNow.AddSeconds(15)
        do {
            if ($window.HasExited) { throw 'Koral exited during UI fixture' }
            $value=& $Predicate
            if ($value) { return $value }
            Start-Sleep -Milliseconds 100
        } while ([DateTime]::UtcNow -lt $deadline)
        try {
            $state=[ordered]@{model=(Model); blocks=@(Blocks); foreground=[KoralNativeUi]::GetForegroundWindow().ToInt64(); expected=$hwnd.ToInt64()}
            $state | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $evidence 'timeout-state.json') -Encoding UTF8
            Capture 'timeout'
        } catch { Write-Warning "Cannot collect timeout state: $_" }
        throw $Message
    }
    function Ctl([string[]]$Arguments) {
        $reply=& $cli ctl --socket $pipe @Arguments
        if ($LASTEXITCODE -ne 0) { throw "ctl failed: $Arguments" }
        return ($reply | ConvertFrom-Json)
    }
    function Model { Ctl @('list','--json') }
    function Blocks { (Ctl @('list-blocks','--json')).blocks }
    function Find-Command([string]$Text) {
        Blocks | Where-Object { $_.command -eq $Text -and $null -ne $_.status } | Select-Object -Last 1
    }
    function Press([uint16[]]$Keys) { [KoralNativeUi]::Chord($hwnd,$Keys) }
    function Type-Text([string]$Text) { [KoralNativeUi]::Text($hwnd,$Text) }
    function Viewport {
        $root=[Windows.Automation.AutomationElement]::FromHandle($hwnd)
        foreach($element in $root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)){
            $pattern=$null
            if($element.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern,[ref]$pattern)){
                return $pattern.DocumentRange.GetText(16384)
            }
        }
        throw 'No accessible terminal text'
    }
    function Send-Command([string]$Command) {
        & $cli ctl --socket $pipe send-text ($Command+[char]13) | Out-Null
        if($LASTEXITCODE -ne 0){throw 'Command input failed'}
        Wait-Until {Find-Command $Command} "Command not completed: $Command"
    }
    function Capture([string]$Name,[switch]$RequireSwatch) {
        Start-Sleep -Milliseconds 250
        $bounds=[KoralNativeUi]::Bounds($hwnd)
        if ($bounds[2] -lt 100 -or $bounds[3] -lt 100) { throw 'Invalid client capture bounds' }
        $bmp=New-Object Drawing.Bitmap($bounds[2],$bounds[3])
        $graphics=[Drawing.Graphics]::FromImage($bmp)
        try {
            $graphics.CopyFromScreen($bounds[0],$bounds[1],0,0,$bmp.Size)
            [KoralNativeUi]::Ensure($hwnd)
            $bmp.Save((Join-Path $evidence "$Name.png"),[Drawing.Imaging.ImageFormat]::Png)
            $pixels=[KoralNativeUi]::PixelEvidence($bmp)
            if ($pixels[0] -lt 100) { throw "Blank or uniform GUI capture: $Name" }
            if ($RequireSwatch -and $pixels[1] -lt 50) { throw "Terminal swatch absent from GUI capture: $Name" }
        } finally { $graphics.Dispose(); $bmp.Dispose() }
    }
    $hwnd=Wait-Until { $handle=[KoralNativeUi]::FindWindow([uint32]$window.Id); if ($handle -ne [IntPtr]::Zero) { $handle } } 'No visible native terminal window'
    $null=Wait-Until {
        $ready=& $cli ctl --socket $pipe list --json 2>$null
        if ($LASTEXITCODE -eq 0) { $ready }
    } 'IPC unavailable'
    $null=Wait-Until { if (@(Blocks).Count -gt 0) { $true } } 'No integrated prompt'
    if ([KoralNativeUi]::GetForegroundWindow() -ne $hwnd) {
        $null=[KoralNativeUi]::SetForegroundWindow($hwnd)
        Start-Sleep -Milliseconds 200
    }
    [KoralNativeUi]::Ensure($hwnd)
    Start-Sleep -Milliseconds 400
    $swatchCommand="Write-Output (([char]27)+'[48;2;17;197;113m'+(' '*32)+([char]27)+'[0m')"
    & $cli ctl --socket $pipe send-text ($swatchCommand+[char]13) | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Swatch input failed' }
    $swatchBlock=Wait-Until { Find-Command $swatchCommand } 'Swatch command failed'
    if ($swatchBlock.status -ne 0) { throw 'Swatch exit status failed' }
    Start-Sleep -Milliseconds 250
    Type-Text 'echo koral-gui-first'
    Start-Sleep -Milliseconds 200
    Press @(13)
    $first=Wait-Until { Find-Command 'echo koral-gui-first' } 'Keyboard input did not reach PowerShell'
    if ($first.status -ne 0) { throw 'First keyboard command failed' }
    Type-Text 'echo koral-gui-second'
    Press @(13)
    $second=Wait-Until { Find-Command 'echo koral-gui-second' } 'Second keyboard command did not complete'
    $output=Ctl @('get-block-output','--block',"$($second.id)",'--json')
    if ($second.status -ne 0 -or $output.output -ne 'koral-gui-second') { throw "Unexpected keyboard command output: $($output.output)" }
    Capture 'terminal' -RequireSwatch
    Press @(17,16,70) # Ctrl+Shift+F
    $null=Wait-Until { Blocks | Where-Object { $_.id -eq $second.id -and $_.folded } } 'GUI fold did not change model'
    Capture 'folded'
    Press @(17,16,70)
    $null=Wait-Until { Blocks | Where-Object { $_.id -eq $second.id -and !$_.folded } } 'GUI unfold did not change model'
    Press @(17,16,66) # Ctrl+Shift+B
    Type-Text 'koral-gui-second'
    Capture 'block-search'
    Press @(27)
    Press @(17,16,89) # Ctrl+Shift+Y
    Capture 'block-diff'
    Press @(27)
    # UI Automation is a real OS accessibility consumer, not a unit-test tree.
    $root=[Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $elements=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    $accessible=@()
    foreach ($element in $elements) {
        $entry=[ordered]@{name=$element.Current.Name; type=$element.Current.ControlType.ProgrammaticName}
        $pattern=$null
        if ($element.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern,[ref]$pattern)) {
            $entry.text=$pattern.DocumentRange.GetText(4096)
        }
        $pattern=$null
        if ($element.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)) {
            $entry.value=$pattern.Current.Value
        }
        $accessible += $entry
    }
    $a11yJson=$accessible | ConvertTo-Json -Depth 4
    [IO.File]::WriteAllText((Join-Path $evidence 'uia.json'),$a11yJson,[Text.UTF8Encoding]::new($false))
    if ($a11yJson -notmatch 'koral-gui-second') { throw 'UI Automation does not expose terminal fixture text' }
    # Select an exact colored output span using real mouse drag. PRIMARY is
    # process-local on Windows, so neither selection nor middle-click paste
    # modifies the system clipboard. Re-execute the pasted echo command.
    $token='echo KORAL_MOUSE_TOKEN'
    $mouseCommand="Write-Output (([char]27)+'[48;2;211;93;174m'+'$token'+([char]27)+'[0m')"
    $mouseBlock=Send-Command $mouseCommand
    if($mouseBlock.status -ne 0){throw 'Mouse fixture failed'}
    Capture 'mouse-fixture'
    $bmp=[Drawing.Bitmap]::FromFile((Join-Path $evidence 'mouse-fixture.png'))
    try {$box=[KoralNativeUi]::ColorBounds($bmp,211,93,174)}
    finally {$bmp.Dispose()}
    $y=[int](($box[1]+$box[3])/2)
    [KoralNativeUi]::Drag($hwnd,$box[0]+1,$y,$box[2]-1,$y)
    Capture 'mouse-selection'
    [KoralNativeUi]::Click($hwnd,$box[0]+4,$box[3]+[int](($box[3]-$box[1]+1)/2),$true)
    Start-Sleep -Milliseconds 150
    Press @(13)
    $pasted=Wait-Until {Find-Command $token} 'PRIMARY middle-click did not paste exact mouse selection'
    $pastedOutput=Ctl @('get-block-output','--block',"$($pasted.id)",'--json')
    if($pasted.status -ne 0 -or $pastedOutput.output -ne 'KORAL_MOUSE_TOKEN'){throw 'PRIMARY paste result mismatch'}
    function Request-PrimaryWrite([string]$Text) {
        $b64=[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($Text))
        $cmd="Write-Output (([char]27)+']5522;type=write:loc=primary:mime=text/plain;$b64'+([char]7))"
        Send-Command $cmd | Out-Null
        Start-Sleep -Milliseconds 250
    }
    $bounds=[KoralNativeUi]::Bounds($hwnd)
    Request-PrimaryWrite 'echo KORAL_CONSENT_DENIED'
    Capture 'primary-consent-deny'
    Press @(27)
    [KoralNativeUi]::Click($hwnd,100,[int]($bounds[3]*0.8),$true)
    Press @(13)
    $retained=Wait-Until {Find-Command $token | Where-Object id -gt $pasted.id} 'Denied write did not preserve PRIMARY selection'
    Request-PrimaryWrite 'echo KORAL_CONSENT_ALLOWED'
    Capture 'primary-consent-allow'
    Press @(17,16,13)
    [KoralNativeUi]::Click($hwnd,100,[int]($bounds[3]*0.8),$true)
    Press @(13)
    $accepted=Wait-Until {Find-Command 'echo KORAL_CONSENT_ALLOWED'} 'Accepted write did not reach PRIMARY selection'
    $acceptedOutput=Ctl @('get-block-output','--block',"$($accepted.id)",'--json')
    if($accepted.status -ne 0 -or $acceptedOutput.output -ne 'KORAL_CONSENT_ALLOWED'){throw 'Accepted PRIMARY output mismatch'}
    # Enable smart folding in the isolated profile, then verify success and
    # failure diverge despite the same number of output lines.
    [IO.File]::AppendAllText((Join-Path $configDir 'koral.conf'),"auto_fold_lines 8`n",[Text.UTF8Encoding]::new($false))
    & $cli ctl --socket $pipe reload | Out-Null
    if($LASTEXITCODE -ne 0){throw 'Config reload failed'}
    $autoCommand='1..30 | ForEach-Object { ''KORAL_AUTO_LINE_''+$_ }'
    $auto=Send-Command $autoCommand
    if(!$auto.folded){throw 'Smart auto-fold did not collapse successful output'}
    $failCommand='1..30 | ForEach-Object { ''KORAL_FAIL_LINE_''+$_ }; cmd.exe /d /c exit 7'
    $failed=Send-Command $failCommand
    if($failed.folded -or $failed.status -ne 7){throw 'Smart auto-fold hid a failed block'}
    Capture 'autofold-failure'
    $beforeScroll=Viewport
    $bounds=[KoralNativeUi]::Bounds($hwnd)
    [KoralNativeUi]::Wheel($hwnd,[int]($bounds[2]/2),[int]($bounds[3]/2),1200)
    $null=Wait-Until {if((Viewport) -ne $beforeScroll){$true}} 'Mouse wheel did not move accessible viewport'
    Capture 'scrollback'
    $beforeMinimap=Viewport
    $dpi=[KoralNativeUi]::GetDpiForWindow($hwnd)
    [KoralNativeUi]::Click($hwnd,$bounds[2]-[int](5*$dpi/96),[int]($bounds[3]*0.9),$false)
    $null=Wait-Until {if((Viewport) -ne $beforeMinimap){$true}} 'Minimap click did not navigate viewport'
    Capture 'minimap'
    Press @(17,16,84) # Ctrl+Shift+T
    $null=Wait-Until { if ((Model).tabs.Count -eq 2) { $true } } 'Keyboard new tab failed'
    $null=Wait-Until { if (@(Blocks).Count -gt 0) { $true } } 'New tab prompt not ready'
    Start-Sleep -Milliseconds 350
    if ($UseAlternateHorizontalBinding) { Press @(17,16,74) } # Ctrl+Shift+J, custom binding diagnostic
    else { Press @(17,16,68) } # Ctrl+Shift+D, default acceptance gate
    $split=Wait-Until { $m=Model; if ($m.tabs[-1].panes.Count -eq 2) { $m } } 'Keyboard split failed'
    Capture 'split'
    $bounds=[KoralNativeUi]::Bounds($hwnd)
    $leftPane=$split.tabs[-1].panes[0].id
    [KoralNativeUi]::Click($hwnd,[int]($bounds[2]*0.25),[int]($bounds[3]*0.7),$false)
    $null=Wait-Until {if((Model).tabs[-1].active_pane -eq $leftPane){$true}} 'Mouse pane focus failed'
    [KoralNativeUi]::Click($hwnd,[int]($bounds[2]*0.75),[int]($bounds[3]*0.7),$false)
    $null=Wait-Until {if((Model).tabs[-1].active_pane -ne $leftPane){$true}} 'Mouse second pane focus failed'
    Press @(17,16,81) # Ctrl+Shift+Q
    $null=Wait-Until { if ((Model).tabs[-1].panes.Count -eq 1) { $true } } 'Keyboard close pane failed'
    Press @(17,16,69) # Ctrl+Shift+E, vertical split
    $vertical=Wait-Until { $m=Model; if ($m.tabs[-1].panes.Count -eq 2) { $m } } 'Keyboard vertical split failed'
    Capture 'split-vertical'
    Press @(17,16,81)
    $null=Wait-Until { if ((Model).tabs[-1].panes.Count -eq 1) { $true } } 'Keyboard close vertical pane failed'
    Press @(17,16,87) # Ctrl+Shift+W
    $null=Wait-Until { if ((Model).tabs.Count -eq 1) { $true } } 'Keyboard close tab failed'
    Press @(17,16,188) # Ctrl+Shift+comma
    $settings=Wait-Until { $m=Model; if ($m.tabs[-1].kind -eq 'settings') { $m } } 'Keyboard Settings failed'
    Capture 'settings'
    $result=[ordered]@{
        result='PENDING_SHUTDOWN'; pid=$window.Id; executableSha256=(Get-FileHash $gui).Hash
        keyboardOutput=$output; manualFold=$true; keyboardSplit=$split; verticalSplit=$vertical; settings=$settings
        defaultHorizontalShortcutVerified=(!$UseAlternateHorizontalBinding)
        horizontalShortcut=$(if ($UseAlternateHorizontalBinding) { 'Ctrl+Shift+J (fixture binding)' } else { 'Ctrl+Shift+D' })
        accessibleFixture=$true; systemClipboardTouched=$false
        mousePrimarySelection=$pastedOutput; autoFoldSuccess=$auto.id; autoFoldFailure=$failed.id
        primaryConsentDenied=$retained.id; primaryConsentAllowed=$acceptedOutput
        mouseScrollback=$true; mouseMinimap=$true; mousePaneFocus=$true; dpi=$dpi
        visualInspectionRequired=@('block-search.png','block-diff.png','folded.png','settings.png')
    }
    $success=$true
} catch {
    $failure=$_
    [IO.File]::WriteAllText((Join-Path $evidence 'failure.txt'),($_ | Out-String),[Text.UTF8Encoding]::new($false))
    throw
} finally {
    try { if ($window) { Stop-SmokeGui $window 5000 $success } }
    catch {
        [IO.File]::WriteAllText((Join-Path $evidence 'cleanup-failure.txt'),($_ | Out-String),[Text.UTF8Encoding]::new($false))
        if (!$failure) { throw }
        Write-Warning "Cleanup also failed: $_"
    }
    finally {
        foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key],'Process') }
        if ($original -ne [IntPtr]::Zero -and [KoralNativeUi]::GetForegroundWindow() -eq $hwnd) {
            $null=[KoralNativeUi]::SetForegroundWindow($original)
        }
    }
}
if ($success) { Write-SmokeResult $result $resultPath $false; Get-Content -LiteralPath $resultPath }
