# Embedded in the executable. Only the tag is taken from the API. This downloads and checks the
# checksum; the app itself then checks the signature against the key built into it.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$repo = 'innoce9t/desktop-cards'
function Test-NewRelease([string]$Tag, [version]$Current) {
    if ($Tag -cnotmatch '\Av(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\z') { return $false }
    return [version]$Tag.Substring(1) -gt $Current
}
function Get-ReleaseHash($Path) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try {
        $stream = [IO.File]::OpenRead($Path)
        try { return [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-','') }
        finally { $stream.Dispose() }
    } finally { $hash.Dispose() }
}
function Confirm-Release($File, $Checksum) {
    $want = (Get-Content -LiteralPath $Checksum -Raw).Trim()
    if ($want -notmatch '^[0-9a-fA-F]{64}$' -or (Get-ReleaseHash $File) -ne $want.ToUpperInvariant()) { throw 'checksum' }
}
function Receive-Release($Tag,$Root) {
    $url = "https://github.com/$repo/releases/download/$Tag/MyFences.exe"
    $dir = Join-Path $Root $Tag
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $file = Join-Path $dir 'MyFences.exe'
    $partial = "$file.partial"
    $sum = "$file.sha256"
    $sig = "$file.sig"
    if ((Test-Path -LiteralPath $file) -and (Test-Path -LiteralPath $sum) -and (Test-Path -LiteralPath $sig)) {
        try { Confirm-Release $file $sum; return } catch {}
    }
    foreach ($pair in @(@("$url.sha256",$sum),@("$url.sig",$sig))) {
        Invoke-WebRequest -UseBasicParsing -Uri $pair[0] -OutFile $pair[1] -TimeoutSec 30
    }
    $expected = (Get-Content -LiteralPath $sum -Raw).Trim()
    if (!(Test-Path -LiteralPath $partial) -or (Get-ReleaseHash $partial) -ne $expected) {
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $partial -TimeoutSec 120
    }
    Confirm-Release $partial $sum
    Move-Item -LiteralPath $partial -Destination $file -Force
}
function Invoke-Update([version]$Current, $Root) {
    $r = Invoke-RestMethod -UseBasicParsing -Uri "https://api.github.com/repos/$repo/releases/latest" -TimeoutSec 20
    $tag = [string]$r.tag_name
    if ($r.draft -or $r.prerelease -or !(Test-NewRelease $tag $Current)) { return 'current' }
    Receive-Release $tag $Root
    return $tag
}
