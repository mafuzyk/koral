[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$Msi,
    [Parameter(Mandatory=$true)][string]$PackageVersion,
    [Parameter(Mandatory=$true)][uri]$InstallerUrl,
    [string]$OutputDir = 'target/dist/windows/winget-draft'
)
$ErrorActionPreference = 'Stop'
if ($InstallerUrl.Scheme -ne 'https' -or $InstallerUrl.UserInfo) { throw 'An HTTPS installer URL is required' }
if ($PackageVersion -notmatch '^[0-9][0-9A-Za-z.-]+$') { throw 'Invalid package version' }
$msiPath = (Resolve-Path -LiteralPath $Msi).Path
$installer = New-Object -ComObject WindowsInstaller.Installer
$db = $installer.GetType().InvokeMember('OpenDatabase','InvokeMethod',$null,$installer,@($msiPath,0))
function Get-Property([string]$name) {
    $view = $db.GetType().InvokeMember('OpenView','InvokeMethod',$null,$db,@("SELECT Value FROM Property WHERE Property = '$name'"))
    $view.GetType().InvokeMember('Execute','InvokeMethod',$null,$view,$null) | Out-Null
    $record = $view.GetType().InvokeMember('Fetch','InvokeMethod',$null,$view,$null)
    return $record.GetType().InvokeMember('StringData','GetProperty',$null,$record,@(1))
}
function Quote-Yaml([string]$value) { return "'" + $value.Replace("'","''") + "'" }
$product = Get-Property 'ProductCode'
$family = Get-Property 'UpgradeCode'
$version = Get-Property 'ProductVersion'
$name = Get-Property 'ProductName'
if ($family -ne '{A26305A7-00D9-420C-85E7-BE28A9AD7F4B}') { throw 'Not the Koral Preview MSI family' }
if ($name -ne "Koral Preview $PackageVersion") { throw 'Package version does not match MSI display name' }
$hash = (Get-FileHash -LiteralPath $msiPath -Algorithm SHA256).Hash
$output = New-Item -ItemType Directory -Force -Path $OutputDir
$yaml = @"
# Draft only. Validate and confirm installer URL after explicit release authorization.
PackageIdentifier: mafuzyk.Koral.Preview
PackageVersion: $(Quote-Yaml $PackageVersion)
PackageLocale: en-US
Publisher: mafuzyk
PublisherUrl: https://github.com/mafuzyk
PackageName: Koral Preview
PackageUrl: https://github.com/mafuzyk/koral
License: GPL-3.0-only
LicenseUrl: https://github.com/mafuzyk/koral/blob/main/LICENSE
ShortDescription: Native GPU-accelerated terminal emulator with structured command blocks.
InstallerType: wix
Scope: user
Installers:
- Architecture: x64
  InstallerUrl: $(Quote-Yaml $InstallerUrl.AbsoluteUri)
  InstallerSha256: $hash
  ProductCode: $(Quote-Yaml $product)
  AppsAndFeaturesEntries:
  - DisplayName: $(Quote-Yaml $name)
    Publisher: mafuzyk
    DisplayVersion: $(Quote-Yaml $version)
    ProductCode: $(Quote-Yaml $product)
    UpgradeCode: $(Quote-Yaml $family)
ManifestType: singleton
ManifestVersion: 1.6.0
"@
$path = Join-Path $output.FullName 'mafuzyk.Koral.Preview.yaml'
[IO.File]::WriteAllText($path,$yaml,(New-Object Text.UTF8Encoding($false)))
Get-Item -LiteralPath $path
