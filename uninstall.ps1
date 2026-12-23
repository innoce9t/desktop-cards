# Removes Desktop Cards from this Windows account. Your files are not touched, and
# your cards stay saved in %LOCALAPPDATA%\MyFences.
# From cmd:  powershell -c "irm https://raw.githubusercontent.com/innoce9t/desktop-cards/main/uninstall.ps1 | iex"
& {
    $ErrorActionPreference = 'Stop'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\MyFences'
    $exe = Join-Path $folder 'MyFences.exe'
    try {
        if (Test-Path $exe) {
            # Exiting puts the desktop icons back.
            $quit = Start-Process $exe '--quit' -PassThru -Wait
            if ($quit.ExitCode -ne 0) { throw 'It is still running. Exit it from the tray and try again.' }
            Remove-Item $exe -Force
            if (-not (Get-ChildItem $folder -Force)) { Remove-Item $folder }
        }
        foreach ($name in 'Desktop Cards.lnk', 'My Fences.lnk') {
            $link = Join-Path ([Environment]::GetFolderPath('Programs')) $name
            if (Test-Path $link) { Remove-Item $link }
        }
        Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' MyFencesV1 -ErrorAction SilentlyContinue
        Remove-Item 'HKCU:\Software\Classes\DesktopBackground\Shell\MyFencesV1' -Recurse -ErrorAction SilentlyContinue
        Write-Host 'Desktop Cards is removed.' -ForegroundColor Green
    } catch {
        Write-Host "Desktop Cards was not removed: $($_.Exception.Message)" -ForegroundColor Red
    }
}
