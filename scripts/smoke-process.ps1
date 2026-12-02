# Lifecycle helper shared by the real smoke and its negative process fixtures.
function Stop-SmokeGui([Diagnostics.Process]$Process,[int]$TimeoutMs,[bool]$RequireGraceful) {
    if ($Process.HasExited) {
        if ($RequireGraceful) { throw 'GUI exited before requested graceful shutdown' }
        return
    }
    $requested = $Process.CloseMainWindow()
    if (!$requested -or !$Process.WaitForExit($TimeoutMs)) {
        if (!$Process.HasExited) {
            $Process.Kill()
            if (!$Process.WaitForExit(5000)) { throw 'Forced GUI termination timed out' }
        }
        throw 'GUI did not close gracefully; smoke invalidated'
    }
    if ($Process.ExitCode -ne 0) { throw "GUI shutdown exit code $($Process.ExitCode)" }
}

function Stop-SmokeWatcher([Diagnostics.Process]$Process,[int]$TimeoutMs,[bool]$VisualOnly,[bool]$RequireGraceful) {
    if (!$Process.HasExited) {
        if ($VisualOnly) {
            $Process.Kill()
            if (!$Process.WaitForExit(5000)) { throw 'Watch termination timed out' }
        } elseif (!$Process.WaitForExit($TimeoutMs)) {
            $Process.Kill()
            if (!$Process.WaitForExit(5000)) { throw 'Forced watch termination timed out' }
            throw 'Watch client did not exit after GUI shutdown'
        }
    }
    if (!$VisualOnly -and $RequireGraceful -and $Process.ExitCode -ne 0) {
        throw "Watch client exited with code $($Process.ExitCode)"
    }
}

function Write-SmokeResult($Result,[string]$Path,[bool]$VisualOnly) {
    if ($VisualOnly) {
        $Result.result = 'VISUAL_INSPECTION_ONLY'
        $Result.shutdownVerified = $false
    } else {
        $Result.result = 'PASS'
        $Result.shutdownVerified = $true
    }
    $temp = "$Path.$([Guid]::NewGuid().ToString('N')).tmp"
    try {
        [IO.File]::WriteAllText($temp,($Result | ConvertTo-Json -Depth 10),(New-Object Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $temp -Destination $Path
    } finally {
        Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue
    }
}
