# Shared local build/snapshot helpers; no claim of signed remote attestation.
$script:SnapshotEncoding = New-Object Text.UTF8Encoding($false)

function Sort-Ordinal([string[]]$Values) {
    # Windows PowerShell and pwsh use different culture/collation providers.
    # Source manifests must not change hash when only the shell changes.
    [Array]::Sort($Values,[StringComparer]::Ordinal)
    $Values
}

function Get-SourceEntries([string]$Repo) {
    Push-Location $Repo
    try {
        $paths = @(& git -c core.quotePath=false ls-files --cached --others --exclude-standard)
        if ($LASTEXITCODE -ne 0) { throw 'Git source enumeration failed' }
        $unique = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        foreach ($path in $paths) { $null=$unique.Add($path) }
        foreach ($path in @(Sort-Ordinal ([string[]]@($unique)))) {
            if ($path -match '[\x00-\x1f\\"]' -or [IO.Path]::IsPathRooted($path) -or ($path -split '/') -contains '..') {
                throw "Unsupported source path: $path"
            }
            if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
                if (Test-Path -LiteralPath $path) { throw "Non-file source entry: $path" }
                continue
            }
            $item = Get-Item -LiteralPath $path -Force
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse source file: $path" }
            for ($parent=$item.Directory; $parent -and $parent.FullName -ne $Repo; $parent=$parent.Parent) {
                if ($parent.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse source directory: $parent" }
            }
            [pscustomobject]@{ path=$path; sha256=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() }
        }
    } finally { Pop-Location }
}

function Get-ManifestText($Entries) {
    return ((@($Entries | ForEach-Object { "$($_.sha256)  $($_.path)" }) -join [char]10) + [char]10)
}

function Get-TextSha256([string]$Text) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($sha.ComputeHash($script:SnapshotEncoding.GetBytes($Text))).Replace('-','').ToLowerInvariant()) }
    finally { $sha.Dispose() }
}

function Assert-SnapshotFiles([string]$Root, $Entries) {
    $actual = @(Get-ChildItem -LiteralPath $Root -Recurse -Force -File | ForEach-Object {
        if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Snapshot reparse point: $_" }
        $_.FullName.Substring($Root.Length+1).Replace('\','/')
    })
    $actual = @(Sort-Ordinal ([string[]]$actual))
    $expected = @(Sort-Ordinal ([string[]]@($Entries.path)))
    if (($actual -join [char]10) -cne ($expected -join [char]10)) { throw 'Snapshot file set changed' }
    foreach ($entry in $Entries) {
        if ((Get-FileHash -LiteralPath (Join-Path $Root $entry.path) -Algorithm SHA256).Hash -ne $entry.sha256) {
            throw "Snapshot content mismatch: $($entry.path)"
        }
    }
}

function Read-VerifiedBuild([string]$Repo,[string]$ReceiptPath) {
    $receipt = Get-Content -LiteralPath $ReceiptPath -Raw | ConvertFrom-Json
    if ($receipt.schema -ne 1 -or $receipt.target -ne 'x86_64-pc-windows-msvc' -or $receipt.profile -ne 'release' -or $receipt.features -ne 'windows-gui') {
        throw 'Incompatible build receipt'
    }
    if ($receipt.snapshotSha256 -notmatch '^[0-9a-f]{64}$' -or $receipt.buildId -notmatch '^[0-9a-f]{32}$') { throw 'Invalid snapshot/build identifier' }
    $root = Join-Path $Repo "target/windows-build/snapshots/$($receipt.buildId)/source"
    $bin = Join-Path $Repo "target/windows-build/snapshots/$($receipt.buildId)/artifacts"
    $current = @(Get-SourceEntries $Repo)
    $manifest = Get-ManifestText $current
    if ((Get-TextSha256 $manifest) -ne $receipt.snapshotSha256) { throw 'Stale build: current source differs from compiled snapshot' }
    Assert-SnapshotFiles $root $current
    if (@($receipt.executables).Count -ne 2) { throw 'Invalid executable inventory' }
    foreach ($name in @('koral.exe','koral-gui.exe')) {
        $item = @($receipt.executables | Where-Object file -ceq $name)
        if ($item.Count -ne 1 -or (Get-FileHash -LiteralPath (Join-Path $bin $name) -Algorithm SHA256).Hash -ne $item[0].sha256) {
            throw "Build executable mismatch: $name"
        }
    }
    $runtime = Join-Path $bin 'conpty'
    $pinned = @{
        'conpty.dll'='e971856f89748dc3b458125e9afdd79b5e9574a7c937676116d3cbbd3b71f492'
        'OpenConsole.exe'='b17e48b07ef153b420f0a6e178bacd31fb4c3390e21ae746586213fc0719a775'
        'CONPTY-LICENSE.txt'=(Get-FileHash -LiteralPath (Join-Path $root 'packaging/windows/CONPTY-LICENSE.txt') -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    if ($receipt.conptyVersion -ne '1.25.261109001' -or @($receipt.conptyFiles).Count -ne $pinned.Count -or @(Get-ChildItem -LiteralPath $runtime -Force).Count -ne $pinned.Count) { throw 'Invalid ConPTY runtime inventory' }
    foreach ($name in $pinned.Keys) {
        $item = @($receipt.conptyFiles | Where-Object file -ceq $name)
        if ($item.Count -ne 1 -or $item[0].sha256 -ne $pinned[$name] -or (Get-FileHash -LiteralPath (Join-Path $runtime $name) -Algorithm SHA256).Hash -ne $pinned[$name]) {
            throw "Runtime mismatch: $name"
        }
    }
    return [pscustomobject]@{ receipt=$receipt; source=$root; bin=$bin; manifest=$manifest; entries=$current }
}
