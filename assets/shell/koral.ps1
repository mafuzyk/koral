# Loaded only in the Koral session. Do not edit the user's PowerShell profile.
if ($global:KoralIntegrationLoaded) { return }
$global:KoralIntegrationLoaded = $true
$global:KoralOriginalPrompt = $function:prompt
$global:KoralCommandStarted = $false
$global:KoralEsc = [char]27
$global:KoralBel = [char]7

function global:Write-KoralMark([string]$Body) {
    [Console]::Write("$global:KoralEsc]$Body$global:KoralBel")
}

function global:prompt {
    # Capture success before running any of our own commands.
    $succeeded = $?
    $exit = $global:LASTEXITCODE
    if ($global:KoralCommandStarted) {
        # LASTEXITCODE persists across PowerShell commands. A fresh
        # PowerShell error must not inherit a previous native exit code.
        $latestError = $Error[0]
        $freshError = $null -ne $latestError -and -not [object]::ReferenceEquals($latestError, $global:KoralErrorBefore)
        $nativeError = $freshError -and ($latestError.FullyQualifiedErrorId -like 'NativeCommandError*' -or $latestError.Exception.GetType().Name -eq 'NativeCommandExitException')
        $status = if ($succeeded) { 0 } elseif ($freshError -and -not $nativeError) { 1 } elseif ($exit -is [int] -and $exit -ne 0) { $exit } else { 1 }
        Write-KoralMark "133;D;$status"
        $global:KoralCommandStarted = $false
    }
    if ($PWD.Provider.Name -eq 'FileSystem') {
        try {
            $uri = ([System.Uri]::new($PWD.ProviderPath)).AbsoluteUri
            Write-KoralMark "7;$uri"
        } catch { }
    }
    $original = if ($global:KoralOriginalPrompt) { & $global:KoralOriginalPrompt } else { "PS $PWD> " }
    # Return the user's prompt unchanged. Do not put a marker into history.
    $global:LASTEXITCODE = $exit
    return "$global:KoralEsc]133;A$global:KoralBel$original$global:KoralEsc]133;B$global:KoralBel"
}

# PSReadLine's Enter handler calls AcceptLine normally. If PSReadLine is absent,
# basic terminal functionality remains, but there is no reliable preexec hook.
if (Get-Module PSReadLine) {
    Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
        param($key, $arg)
        $line = $null
        $cursor = 0
        [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
        # Incomplete input must stay in the normal multiline editor.
        $tokens = $null
        $errors = $null
        [void][System.Management.Automation.Language.Parser]::ParseInput($line, [ref]$tokens, [ref]$errors)
        if ($errors | Where-Object IncompleteInput) {
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine($key, $arg)
            return
        }
        [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine($key, $arg)
        if (-not [string]::IsNullOrWhiteSpace($line)) {
            $global:KoralErrorBefore = $Error[0]
            $encoded = $null
            # Bound the encoded OSC below the terminal's 64 KiB scanner cap.
            if ($line.Length -le 16000) {
                try { $encoded = [System.Uri]::EscapeDataString($line) } catch { }
            }
            if ($null -ne $encoded -and $encoded.Length -le 60000) {
                Write-KoralMark "133;C;cmdline_url=$encoded"
            } else {
                Write-KoralMark "133;C"
            }
            $global:KoralCommandStarted = $true
        }
    }
}
