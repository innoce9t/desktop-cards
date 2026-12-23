# Makes the Microsoft Store package: target\store\DesktopCards_<version>_x64.msix
# It is not signed; the Store signs it. Needs the Windows SDK.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $sdk) { throw 'Install the Windows SDK first.' }
$out = Join-Path $root 'target\store'
$files = Join-Path $out 'package'
Push-Location $root
try {
    cargo build --locked --release --features store --target-dir target/store-build
    if ($LASTEXITCODE) { throw 'The build failed' }
    $version = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version
} finally { Pop-Location }
if (Test-Path $files) { Remove-Item $files -Recurse }
New-Item -ItemType Directory -Force "$files\images" | Out-Null
Copy-Item "$root\target\store-build\release\desktop-cards.exe" "$files\DesktopCards.exe"
Copy-Item "$PSScriptRoot\images\*.png" "$files\images"
Copy-Item "$root\LICENSE", "$root\THIRD-PARTY-NOTICES.md" $files
$xml = [IO.File]::ReadAllText("$PSScriptRoot\AppxManifest.xml").Replace('Version="0.0.0.0"', "Version=`"$version.0`"")
[IO.File]::WriteAllText("$files\AppxManifest.xml", $xml)
$pri = Join-Path $sdk.DirectoryName 'makepri.exe'
& $pri createconfig /cf "$out\priconfig.xml" /dq en-US /o | Out-Null
if ($LASTEXITCODE) { throw 'makepri createconfig failed' }
# One index for every icon size; by default it is split up for bundles.
$config = [xml](Get-Content "$out\priconfig.xml" -Raw)
$split = $config.resources.SelectSingleNode('packaging')
if ($split) { [void]$config.resources.RemoveChild($split); $config.Save("$out\priconfig.xml") }
& $pri new /pr $files /cf "$out\priconfig.xml" /of "$files\resources.pri" /o | Out-Null
if ($LASTEXITCODE) { throw 'makepri failed' }
$package = Join-Path $out "DesktopCards_$($version)_x64.msix"
& $sdk.FullName pack /o /d $files /p $package | Out-Null
if ($LASTEXITCODE) { throw 'makeappx failed' }
$package
