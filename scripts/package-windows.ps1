[CmdletBinding()]
param(
    [string]$BuildReceipt = "target/windows-build/receipt.json",
    [string]$OutputDir = "target/dist/windows",
    [Parameter(Mandatory=$true)][string]$WixDll,
    [string]$MsiVersion = "2.0.0"
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
Push-Location $repo
$lock = $null
try {
    . "$PSScriptRoot\windows-source-snapshot.ps1"
    $receiptPath = (Resolve-Path -LiteralPath $BuildReceipt).Path
    $receiptHash = (Get-FileHash -LiteralPath $receiptPath).Hash
    $verified = Read-VerifiedBuild $repo $receiptPath
    $buildId = $verified.receipt.buildId
    $bin = $verified.bin
    $source = $verified.source
    $wix = (Resolve-Path $WixDll).Path
    $out = [IO.Path]::GetFullPath((Join-Path $repo $OutputDir))
    New-Item -ItemType Directory -Force $out | Out-Null
    $lock = [IO.File]::Open((Join-Path $out 'package.lock'),[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
    $pending = Join-Path $out ("pending-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $pending | Out-Null
    $cli = Join-Path $bin 'koral.exe'
    $gui = Join-Path $bin 'koral-gui.exe'
    foreach ($file in @($cli,$gui)) {
        if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing executable: $file" }
    }
    $display = (& $cli --version).Trim() -replace '^koral ', ''
    if ($LASTEXITCODE -ne 0 -or $display -notmatch '^[0-9A-Za-z.-]+$') { throw "Cannot determine executable version" }
    $prefix = "koral-$display-x86_64-windows-preview"
    $zip = Join-Path $pending "$prefix.zip"
    $msi = Join-Path $pending "$prefix.msi"
    $stageName = "stage-$display-$buildId-$([Guid]::NewGuid().ToString('N'))"
    $stage = Join-Path $pending $stageName
    New-Item -ItemType Directory -Force $stage | Out-Null
    $portableFiles = @($cli,$gui,"$source\LICENSE","$source\README.md","$source\assets\xterm-koral.terminfo")
    Copy-Item -LiteralPath $portableFiles -Destination $stage -Force
    $stagedFiles = @($portableFiles | ForEach-Object { Join-Path $stage ([IO.Path]::GetFileName($_)) })
    $runtimeStage = Join-Path $stage 'conpty'
    New-Item -ItemType Directory -Force $runtimeStage | Out-Null
    Copy-Item -LiteralPath "$bin\conpty\conpty.dll","$bin\conpty\OpenConsole.exe","$bin\conpty\CONPTY-LICENSE.txt" -Destination $runtimeStage -Force
    if (@(Get-ChildItem -LiteralPath $runtimeStage -Force).Count -ne 3) { throw 'Unexpected staged runtime entries' }
    Compress-Archive -LiteralPath @($stagedFiles + $runtimeStage) -DestinationPath $zip -Force
    # Check the actual extracted archive against the byte-verified source and
    # runtime, not just the ZIP container's hash.
    $portableEntries = @(
        $portableFiles | ForEach-Object {
            @{path=[IO.Path]::GetFileName($_);sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()}
        }
    )
    $portableEntries += @($verified.receipt.conptyFiles | ForEach-Object {
        @{path="conpty/$($_.file)";sha256=$_.sha256}
    })
    Assert-SnapshotFiles $stage $portableEntries
    $extracted = Join-Path $pending 'zip-check'
    Expand-Archive -LiteralPath $zip -DestinationPath $extracted
    Assert-SnapshotFiles $extracted $portableEntries
    & dotnet $wix build -arch x64 -d "BinDir=$bin" -d "RepoDir=$source" -d "DisplayVersion=$display" -d "ProductVersion=$MsiVersion" "$source\packaging\windows\koral-preview.wxs" -o $msi
    if ($LASTEXITCODE -ne 0) { throw "WiX build failed: $LASTEXITCODE" }
    $files = @($zip,$msi)
    $hashes = @($files | ForEach-Object { Get-FileHash -LiteralPath $_ -Algorithm SHA256 })
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllLines((Join-Path $pending 'SHA256SUMS'),[string[]]@($hashes | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" }),$utf8)
    # Recheck after packaging, then record the actual build receipt.
    $verified = Read-VerifiedBuild $repo $receiptPath
    if ($verified.receipt.buildId -ne $buildId -or (Get-FileHash -LiteralPath $receiptPath).Hash -ne $receiptHash) { throw 'Build receipt changed during packaging' }
    $sourceManifest = Join-Path $pending 'SOURCE-SHA256SUMS'
    [IO.File]::WriteAllText($sourceManifest,$verified.manifest,$utf8)
    Copy-Item -LiteralPath $receiptPath -Destination (Join-Path $pending 'BUILD-RECEIPT.json') -Force
    if ((Get-FileHash -LiteralPath (Join-Path $pending 'BUILD-RECEIPT.json')).Hash -ne $receiptHash) { throw 'Receipt copy mismatch' }
    $metadata = [ordered]@{
        version=$display
        msiVersion=$MsiVersion
        gitCommit=$verified.receipt.gitCommit
        dirty=$verified.receipt.dirty
        buildId=$verified.receipt.buildId
        sourceLinkage=$verified.receipt.claim
        conptyVersion=$verified.receipt.conptyVersion
        conptyFiles=$verified.receipt.conptyFiles
        sourceManifestSha256=(Get-FileHash -LiteralPath $sourceManifest -Algorithm SHA256).Hash.ToLowerInvariant()
        sourceFileCount=$verified.entries.Count
        executableHashes=@($cli,$gui | ForEach-Object { @{file=[IO.Path]::GetFileName($_);sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()} })
        rustc=$verified.receipt.rustc
        cargo=$verified.receipt.cargo
        wix=(& dotnet $wix --version)
        target='x86_64-pc-windows-msvc'
        buildProfile='release'
        signatureStatus='unsigned local preview'
        portableDirectory=$stageName
        portableFiles=$portableEntries
        artifacts=@($hashes | ForEach-Object { @{file=[IO.Path]::GetFileName($_.Path);sha256=$_.Hash.ToLowerInvariant()} })
    }
    [IO.File]::WriteAllText((Join-Path $pending 'provenance.json'),($metadata | ConvertTo-Json -Depth 6),$utf8)
    # Provenance is the last published file. A failed/incomplete publication
    # cannot leave an old provenance claiming that new files were verified.
    $published = Join-Path $out 'provenance.json'
    Remove-Item -LiteralPath $published -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $published) { throw 'Cannot invalidate previous package metadata' }
    Move-Item -LiteralPath $stage -Destination (Join-Path $out $stageName)
    foreach ($name in @("$prefix.zip","$prefix.msi",'SHA256SUMS','SOURCE-SHA256SUMS','BUILD-RECEIPT.json','provenance.json')) {
        Move-Item -LiteralPath (Join-Path $pending $name) -Destination (Join-Path $out $name) -Force
    }
    Get-Item -LiteralPath (Join-Path $out "$prefix.zip"),(Join-Path $out "$prefix.msi")
} finally {
    if ($lock) { $lock.Dispose() }
    Pop-Location
}
