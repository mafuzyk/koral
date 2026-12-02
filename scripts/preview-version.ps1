# Strict ordering for the release scheme used by Koral. No implicit
# coercion of MSI product version into application version.
function Get-KoralPreviewVersionParts([string]$Name) {
    if ($Name -cnotmatch '^Koral Preview (0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(alpha|beta|rc)\.(0|[1-9]\d*))?$') {
        throw "Unsupported application version: $Name"
    }
    $stage = switch ($Matches[4]) {
        'alpha' { 0 }
        'beta' { 1 }
        'rc' { 2 }
        default { 3 }
    }
    @([uint64]$Matches[1],[uint64]$Matches[2],[uint64]$Matches[3],[uint64]$stage,[uint64]$Matches[5])
}
function Compare-KoralPreviewVersion([string]$First,[string]$Second) {
    $a = @(Get-KoralPreviewVersionParts $First)
    $b = @(Get-KoralPreviewVersionParts $Second)
    for ($i=0;$i -lt 5;$i++) {
        if ($a[$i] -lt $b[$i]) { return -1 }
        if ($a[$i] -gt $b[$i]) { return 1 }
    }
    return 0
}
