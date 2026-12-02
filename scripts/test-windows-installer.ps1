[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Msi,
    [Parameter(Mandatory=$true)][string]$UpgradeMsi,
    [string]$EvidenceDir = 'target/installer-test',
    [switch]$LegacyFirst,
    [switch]$RequireDifferentBinaries,
    [switch]$RequireDifferentApplicationVersions,
    [switch]$VerifyPreservation,
    [string]$PreviousRunId,
    [string]$ExpectedPreviousMsiSha256,
    [string]$BuildReceipt = 'target/windows-build/receipt.json'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
Push-Location $repo
try {
    $first = (Resolve-Path $Msi).Path
    $upgrade = (Resolve-Path $UpgradeMsi).Path
    $firstMsiHash = (Get-FileHash -LiteralPath $first).Hash
    $upgradeMsiHash = (Get-FileHash -LiteralPath $upgrade).Hash
    if ($ExpectedPreviousMsiSha256 -and ($ExpectedPreviousMsiSha256 -notmatch '^[0-9a-fA-F]{64}$' -or $firstMsiHash -ne $ExpectedPreviousMsiSha256)) {
        throw 'Prior MSI hash differs from approved artifact'
    }
    if ($PreviousRunId -and ($PreviousRunId -notmatch '^\d+$' -or !$ExpectedPreviousMsiSha256)) { throw 'Invalid prior run provenance' }
    $evidence = [IO.Path]::GetFullPath((Join-Path $repo $EvidenceDir))
    New-Item -ItemType Directory -Force $evidence | Out-Null
    $resultPath = Join-Path $evidence 'result.json'
    Remove-Item -LiteralPath $resultPath -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $resultPath) { throw 'Cannot remove stale installer result' }
    $receipt = Get-Content -LiteralPath $BuildReceipt -Raw | ConvertFrom-Json
    $install = Join-Path $evidence ("installed-"+[Guid]::NewGuid())
    $installer = New-Object -ComObject WindowsInstaller.Installer
    function Get-MsiProperty([string]$path,[string]$name) {
        $db = $installer.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$installer,@($path,0))
        $query = 'SELECT Value FROM Property WHERE Property = '''+$name+''''
        $view = $db.GetType().InvokeMember('OpenView','InvokeMethod',$null,$db,@($query))
        $view.GetType().InvokeMember('Execute','InvokeMethod',$null,$view,$null) | Out-Null
        $record = $view.GetType().InvokeMember('Fetch','InvokeMethod',$null,$view,$null)
        return $record.GetType().InvokeMember('StringData','GetProperty',$null,$record,@(1))
    }
    $oldCode = Get-MsiProperty $first 'ProductCode'
    $newCode = Get-MsiProperty $upgrade 'ProductCode'
    $family = Get-MsiProperty $first 'UpgradeCode'
    if ($oldCode -eq $newCode -or $family -ne (Get-MsiProperty $upgrade 'UpgradeCode')) {
        throw 'Test requires distinct products within the same preview upgrade family'
    }
    if ($family -ne '{A26305A7-00D9-420C-85E7-BE28A9AD7F4B}') { throw 'Not the isolated Koral Preview family' }
    $oldProductVersion = [version](Get-MsiProperty $first 'ProductVersion')
    $newProductVersion = [version](Get-MsiProperty $upgrade 'ProductVersion')
    if ($newProductVersion -le $oldProductVersion) { throw 'Upgrade MSI ProductVersion must increase' }
    # Koral preview versions use numbered alpha/beta/rc prereleases (or
    # stable versions). Refuse unknown version schemes instead of ordering
    # lexically, which would put alpha.10 before alpha.9.
    . "$PSScriptRoot\preview-version.ps1"
    $oldDisplay = Get-MsiProperty $first 'ProductName'
    $newDisplay = Get-MsiProperty $upgrade 'ProductName'
    if ($RequireDifferentApplicationVersions) {
        if ((Compare-KoralPreviewVersion $oldDisplay $newDisplay) -ge 0) { throw 'Application version must strictly increase' }
    }
    $existing = @($installer.GetType().InvokeMember('RelatedProducts','GetProperty',$null,$installer,@($family)) | Where-Object { $_ })
    if ($existing.Count -gt 0) { throw 'Existing preview installed; refusing to replace it' }
    $userPath = [Environment]::GetEnvironmentVariable('Path','User')
    function Run-Msi([string]$arguments,[string]$log) {
        $p = Start-Process "$env:SystemRoot\System32\msiexec.exe" -ArgumentList ($arguments+' /qn /norestart /l*v "'+$log+'"') -Wait -PassThru
        if ($p.ExitCode -ne 0) { throw "msiexec exit code $($p.ExitCode); see $log" }
    }
    function Is-Installed([string]$code) {
        return $installer.GetType().InvokeMember('ProductState','GetProperty',$null,$installer,@($code)) -eq 5
    }
    function Assert-Runtime {
        foreach ($file in $receipt.conptyFiles) {
            if ((Get-FileHash -LiteralPath (Join-Path "$install\conpty" $file.file) -Algorithm SHA256).Hash -ne $file.sha256) {
                throw "Installed runtime hash mismatch: $($file.file)"
            }
        }
    }
    function Assert-Executables {
        foreach ($file in $receipt.executables) {
            if ((Get-FileHash -LiteralPath (Join-Path $install $file.file) -Algorithm SHA256).Hash -ne $file.sha256) {
                throw "Installed executable hash mismatch: $($file.file)"
            }
        }
    }
    try {
        Run-Msi ('/i "'+$first+'" ADDLOCAL=Core INSTALLFOLDER="'+$install+'"') (Join-Path $evidence 'install.log')
        if (!(Is-Installed $oldCode) -or !(Test-Path "$install\koral.exe") -or !(Test-Path "$install\koral-gui.exe")) { throw 'Install postcondition failed' }
        $firstVersion = & "$install\koral.exe" --version
        if ($LASTEXITCODE -ne 0) { throw 'Installed CLI failed' }
        if ($oldDisplay -cne ('Koral Preview '+($firstVersion -replace '^koral ',''))) { throw 'Initial executable version differs from MSI display version' }
        $oldHash = (Get-FileHash "$install\koral.exe").Hash
        if (!$LegacyFirst) { Assert-Runtime; Assert-Executables }
        $profile=Join-Path $evidence ("preservation-profile-"+[Guid]::NewGuid())
        if ($VerifyPreservation) {
            $config=Join-Path $profile 'roaming/koral/koral.conf'
            New-Item -ItemType Directory -Force (Split-Path $config -Parent) | Out-Null
            [IO.File]::WriteAllText($config,"opacity 1.0`nfont_size 14`n",[Text.UTF8Encoding]::new($false))
            & "$PSScriptRoot\smoke-windows.ps1" -BinDir $install -EvidenceDir "$EvidenceDir/initial-smoke" -PreservationProfile $profile
            $session=Join-Path $profile 'local/koral/state/sessions/smoke.json'
            $configHash=(Get-FileHash -LiteralPath $config).Hash
            $sessionHash=(Get-FileHash -LiteralPath $session).Hash
        }
        Run-Msi ('/i "'+$upgrade+'" ADDLOCAL=Core INSTALLFOLDER="'+$install+'"') (Join-Path $evidence 'upgrade.log')
        if ((Is-Installed $oldCode) -or !(Is-Installed $newCode)) { throw 'Major upgrade did not replace the first preview' }
        $secondVersion = & "$install\koral.exe" --version
        if ($LASTEXITCODE -ne 0) { throw 'Upgraded CLI failed' }
        if ($newDisplay -cne ('Koral Preview '+($secondVersion -replace '^koral ',''))) { throw 'Upgraded executable version differs from MSI display version' }
        $newHash = (Get-FileHash "$install\koral.exe").Hash
        if ($RequireDifferentBinaries -and $oldHash -eq $newHash) { throw 'Upgrade did not replace executable bytes' }
        if ($RequireDifferentApplicationVersions -and $firstVersion -eq $secondVersion) { throw 'Application versions are identical; MSI ProductVersion alone is insufficient' }
        Assert-Runtime
        Assert-Executables
        if ($VerifyPreservation) {
            if ((Get-FileHash -LiteralPath $config).Hash -ne $configHash -or (Get-FileHash -LiteralPath $session).Hash -ne $sessionHash) { throw 'Upgrade changed preserved profile bytes' }
            & "$PSScriptRoot\smoke-windows.ps1" -BinDir $install -EvidenceDir "$EvidenceDir/installed-smoke" -PreservationProfile $profile -RequireExistingSession
            if ((Get-FileHash -LiteralPath $config).Hash -ne $configHash) { throw 'Upgraded application changed preserved configuration' }
        } else {
            & "$PSScriptRoot\smoke-windows.ps1" -BinDir $install -EvidenceDir "$EvidenceDir/installed-smoke"
        }
        $smoke = Get-Content (Join-Path $evidence 'installed-smoke/result.json') -Raw | ConvertFrom-Json
        if ($smoke.result -ne 'PASS' -or !$smoke.shutdownVerified) { throw 'Installed runtime smoke failed' }
        if ($VerifyPreservation) {
            $upgradedSessionHash=(Get-FileHash -LiteralPath $session).Hash
        }
        Run-Msi "/x $newCode" (Join-Path $evidence 'uninstall.log')
        if ((Is-Installed $newCode) -or (Test-Path "$install\koral.exe") -or (Test-Path "$install\koral-gui.exe")) { throw 'Uninstall postcondition failed' }
        foreach ($file in $receipt.conptyFiles) {
            if (Test-Path -LiteralPath (Join-Path "$install\conpty" $file.file)) { throw "Runtime file survived uninstall: $($file.file)" }
        }
        if ($userPath -ne [Environment]::GetEnvironmentVariable('Path','User')) { throw 'User PATH changed unexpectedly' }
        if ($VerifyPreservation -and ((Get-FileHash -LiteralPath $config).Hash -ne $configHash -or (Get-FileHash -LiteralPath $session).Hash -ne $upgradedSessionHash)) {
            throw 'Uninstall changed the isolated preserved profile'
        }
        [ordered]@{
            result='PASS'; initialProduct=$oldCode; upgradedProduct=$newCode
            firstVersion=$firstVersion; secondVersion=$secondVersion
            firstMsiVersion=(Get-MsiProperty $first 'ProductVersion')
            upgradeMsiVersion=(Get-MsiProperty $upgrade 'ProductVersion')
            pathUnchanged=$true; installDirectory=$install
            oldExecutableSha256=$oldHash; newExecutableSha256=$newHash
            differentBinaries=($oldHash -ne $newHash); runtimeVerified=$true; installedSmoke=$smoke.result
            differentApplicationVersions=($firstVersion -ne $secondVersion)
            firstMsiSha256=$firstMsiHash; upgradeMsiSha256=$upgradeMsiHash
            previousRunId=$PreviousRunId
            semanticProgressionVerified=[bool]$RequireDifferentApplicationVersions
            preservedProfileVerified=[bool]($VerifyPreservation -and $smoke.preservedSessionRestored)
            notes='Per-user Core-only lifecycle with installed runtime and GUI smoke; no shortcuts or PATH feature installed.'
        } | ConvertTo-Json | Set-Content (Join-Path $evidence 'result.json') -Encoding UTF8
        Get-Content (Join-Path $evidence 'result.json')
    } finally {
        # Clean up only products created by this test, never an existing installation.
        foreach ($code in @($newCode,$oldCode)) {
            if (Is-Installed $code) {
                Run-Msi "/x $code" (Join-Path $evidence "cleanup-$code.log")
            }
        }
    }
} finally { Pop-Location }
