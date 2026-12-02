$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\preview-version.ps1"
$cases = @(
    @('2.0.0-alpha.3','2.0.0-alpha.4',-1),
    @('2.0.0-alpha.9','2.0.0-alpha.10',-1),
    @('2.0.0-alpha.10','2.0.0-alpha.9',1),
    @('2.0.0-alpha.9','2.0.0-beta.1',-1),
    @('2.0.0-beta.9','2.0.0-rc.1',-1),
    @('2.0.0-rc.9','2.0.0',-1),
    @('2.0.0','2.0.1-alpha.1',-1),
    @('2.0.0-alpha.4','2.0.0-alpha.4',0),
    @('2.0.0','2.0.0',0)
)
foreach ($case in $cases) {
    $actual = Compare-KoralPreviewVersion ("Koral Preview "+$case[0]) ("Koral Preview "+$case[1])
    if ($actual -ne $case[2]) { throw "Unexpected comparison: $case => $actual" }
}
foreach ($invalid in '2.0.0-alpha.04','2.0.0-unknown.1','2.0.0.4','02.0.0','2.0.0-alpha') {
    $failed = $false
    try { $null = Get-KoralPreviewVersionParts ("Koral Preview "+$invalid) } catch { $failed = $true }
    if (!$failed) { throw "Invalid version accepted: $invalid" }
}
'PASS: 9 ordering and 5 invalid-version cases'
