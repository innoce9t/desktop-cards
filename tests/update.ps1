$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\..\src\update.ps1"
foreach ($bad in @('v1.1.0','v1.0.9','v1.2.0-beta','v1.2.0/..','v1.02.3','v1.1.2.3','abc')) {
    if (Test-NewRelease $bad '1.1.0') { throw "Accepted $bad" }
}
if (!(Test-NewRelease 'v1.10.1' '1.9.4')) { throw 'Numeric version comparison failed' }
function Invoke-RestMethod { return @{tag_name='v1.2.3'; prerelease=$false; draft=$false} }
function Invoke-WebRequest {
    param([switch]$UseBasicParsing,$Uri,$OutFile,$TimeoutSec)
    if (!$Uri.StartsWith('https://github.com/innoce9t/desktop-cards/releases/download/v1.2.3/MyFences.exe')) {throw 'Unexpected URL'}
    if ($Uri.EndsWith('.sha256')) {
        Set-Content -LiteralPath $OutFile -Value $script:sum -Encoding ascii
    } elseif ($Uri.EndsWith('.sig')) {
        [IO.File]::WriteAllBytes($OutFile, [byte[]]::new(64))
    } else {
        [IO.File]::WriteAllText($OutFile,'fake')
    }
}
$root = Join-Path ([IO.Path]::GetTempPath()) ("mf-test-" + [guid]::NewGuid().ToString())
$dir = Join-Path $root 'v1.2.3'
$file = Join-Path $dir 'MyFences.exe'
try {
    $script:sum = '0'*64
    try { Invoke-Update '1.1.0' $root; throw 'Accepted corrupt file' }
    catch { if ($_.Exception.Message -ne 'checksum') {throw} }
    if (Test-Path -LiteralPath $file) { throw 'Exposed corrupt executable' }
    $script:sum = "b5d54c39e66671c9731b9f471e585d8262cd4f54963f0c93082d8dcf334d4c78"
    if ((Get-ReleaseHash "$file.partial") -ne $script:sum) { throw "Wrong digest" }
    $script:sum = $script:sum.ToUpperInvariant() # Windows writes upper case
    if ((Invoke-Update '1.1.0' $root) -ne 'v1.2.3' -or !(Test-Path -LiteralPath $file) -or !(Test-Path -LiteralPath "$file.sig")) { throw 'Failed staging' }
    if ((Invoke-Update '1.2.3' $root) -ne 'current') {throw 'Downloaded twice'}
    Write-Output 'Update tests passed'
} finally {
    foreach ($suffix in @('','.partial','.sha256','.sig')) {
        Remove-Item -LiteralPath "$file$suffix" -Force -ErrorAction SilentlyContinue
    }
    [IO.Directory]::Delete($dir,$false)
    [IO.Directory]::Delete($root,$false)
}