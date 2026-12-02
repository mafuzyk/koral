[CmdletBinding()]
param([string]$CacheDirectory = 'target/windows-build/cargo-cache')
$ErrorActionPreference='Stop'
$repo=(Resolve-Path (Split-Path $PSScriptRoot -Parent)).Path
. "$PSScriptRoot\windows-source-snapshot.ps1"
$work=Join-Path $repo 'target/windows-build'
New-Item -ItemType Directory -Force $work | Out-Null
# Serialize receipt publication and the full shared-cache build/copy window.
# OS releases the exclusive file handle even if the process is terminated.
$lock = [IO.File]::Open((Join-Path $work 'build.lock'),[IO.FileMode]::OpenOrCreate,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None)
try {
$receiptPath=Join-Path $work 'receipt.json'
Remove-Item -LiteralPath $receiptPath -ErrorAction SilentlyContinue
$entries=@(Get-SourceEntries $repo)
$manifest=Get-ManifestText $entries
$hash=Get-TextSha256 $manifest
$buildId=[Guid]::NewGuid().ToString('N')
$root=Join-Path $work "snapshots/$buildId"
$source=Join-Path $root 'source'
$artifacts=Join-Path $root 'artifacts'
New-Item -ItemType Directory -Force $source,$artifacts | Out-Null
foreach ($entry in $entries) {
    $destination=Join-Path $source $entry.path
    New-Item -ItemType Directory -Force (Split-Path $destination -Parent) | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo $entry.path) -Destination $destination
}
Assert-SnapshotFiles $source $entries
$commit=(& git -C $repo rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Cannot read Git HEAD' }
$dirty=[bool](& git -C $repo status --porcelain)
# Cargo cache outside snapshot. Force the two deliverables to be emitted
# by this cargo invocation; never reuse binaries from the ordinary target dir.
$cache=[IO.Path]::GetFullPath((Join-Path $repo $CacheDirectory))
$cacheRoot=[IO.Path]::GetFullPath((Join-Path $work 'cargo-cache'))
if ($cache -ne $cacheRoot -and !$cache.StartsWith($cacheRoot + [IO.Path]::DirectorySeparatorChar,[StringComparison]::OrdinalIgnoreCase)) {
    throw 'Snapshot builds require a dedicated cache under target/windows-build/cargo-cache, not the ordinary target directory'
}
$output=Join-Path $cache 'x86_64-pc-windows-msvc/release'
foreach ($name in 'koral.exe','koral-gui.exe') {
    $old=Join-Path $output $name
    Remove-Item -LiteralPath $old -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $old) { throw "Cannot remove stale build output $name" }
}
Push-Location $source
try {
    & cargo build --release --locked --target x86_64-pc-windows-msvc --features windows-gui --bins --target-dir $cache
    if ($LASTEXITCODE -ne 0) { throw 'Snapshot build failed' }
} finally { Pop-Location }
Assert-SnapshotFiles $source $entries
if ((Get-TextSha256 (Get-ManifestText @(Get-SourceEntries $repo))) -ne $hash) { throw 'Working source changed during build; discard receipt and retry' }
$executables=@(foreach ($name in 'koral.exe','koral-gui.exe') {
    $file=Join-Path $output $name
    if (!(Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing compiler output: $name" }
    Copy-Item -LiteralPath $file -Destination $artifacts
    @{file=$name;sha256=(Get-FileHash -LiteralPath (Join-Path $artifacts $name) -Algorithm SHA256).Hash.ToLowerInvariant()}
})
$runtime = Join-Path $artifacts 'conpty'
& "$repo\scripts\prepare-conpty.ps1" -OutputDir "target/windows-build/snapshots/$buildId/artifacts/conpty"
$runtimeHashes = @(Get-ChildItem -LiteralPath $runtime -File | Sort-Object Name | ForEach-Object {
    @{file=$_.Name;sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()}
})
if ((Get-TextSha256 (Get-ManifestText @(Get-SourceEntries $repo))) -ne $hash) { throw 'Working source changed during runtime preparation' }
$receipt=[ordered]@{
    schema=1; buildId=$buildId; snapshotSha256=$hash; gitCommit=$commit; dirty=$dirty
    sourceFileCount=$entries.Count; target='x86_64-pc-windows-msvc'; profile='release'; features='windows-gui'
    rustc=(& rustc --version); cargo=(& cargo --version); executables=$executables
    conptyVersion='1.25.261109001'; conptyFiles=$runtimeHashes
    claim='Local observed Cargo build from byte-verified copied source snapshot; unsigned, not a third-party attestation.'
}
[IO.File]::WriteAllText((Join-Path $root 'SOURCE-SHA256SUMS'),$manifest,$script:SnapshotEncoding)
$json=$receipt | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText((Join-Path $root 'receipt.json'),$json,$script:SnapshotEncoding)
[IO.File]::WriteAllText("$receiptPath.$buildId.tmp",$json,$script:SnapshotEncoding)
Move-Item -LiteralPath "$receiptPath.$buildId.tmp" -Destination $receiptPath
Get-Content -LiteralPath $receiptPath
} finally { $lock.Dispose() }
