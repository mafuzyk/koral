[CmdletBinding()]
param([string]$OutputDir = 'target/test-tools/pinned-conpty')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
Push-Location $repo
try {
    $version = '1.25.261109001'
    $id = 'microsoft.windows.console.conpty'
    $cache = Join-Path $repo 'target/test-tools/conpty-package'
    New-Item -ItemType Directory -Force $cache | Out-Null
    $package = Join-Path $cache "$id.$version.nupkg"
    $expected = 'C00E856DA8B699496C17627EA66B561284531E2022B081A86C5C49F6EE2BF57144BA0F499CE9F4CEE70F2C86FF7B3F77266E09517AFCA63F9702CC16669CCB5E'
    if (!(Test-Path -LiteralPath $package)) {
        Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg" -OutFile "$package.download"
        if ((Get-FileHash "$package.download" -Algorithm SHA512).Hash -ne $expected) { throw 'ConPTY package hash mismatch' }
        Move-Item -LiteralPath "$package.download" -Destination $package
    }
    if ((Get-FileHash $package -Algorithm SHA512).Hash -ne $expected) { throw 'ConPTY package hash mismatch' }
    $out = [IO.Path]::GetFullPath((Join-Path $repo $OutputDir))
    New-Item -ItemType Directory -Force $out | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($package)
    try {
        $files = @(
            @{entry='runtimes/win-x64/native/conpty.dll';name='conpty.dll';hash='E971856F89748DC3B458125E9AFDD79B5E9574A7C937676116D3CBBD3B71F492'},
            @{entry='build/native/runtimes/x64/OpenConsole.exe';name='OpenConsole.exe';hash='B17E48B07EF153B420F0A6E178BACD31FB4C3390E21AE746586213FC0719A775'}
        )
        foreach ($file in $files) {
            $entry = $archive.GetEntry($file.entry)
            if (!$entry) { throw "Missing pinned package member $($file.entry)" }
            $dest = Join-Path $out $file.name
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$dest,$true)
            if ((Get-FileHash $dest -Algorithm SHA256).Hash -ne $file.hash) { throw "Pinned runtime hash mismatch: $dest" }
            $signature = Get-AuthenticodeSignature -LiteralPath $dest
            if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation(?:,|$)') {
                throw "ConPTY signature verification failed: $dest ($($signature.Status))"
            }
        }
    } finally { $archive.Dispose() }
    Copy-Item -LiteralPath "$repo\packaging\windows\CONPTY-LICENSE.txt" -Destination $out -Force
    Get-ChildItem -LiteralPath $out -File | Get-FileHash -Algorithm SHA256
} finally { Pop-Location }
