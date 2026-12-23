# Installs Desktop Cards for this Windows account. No administrator rights needed.
# From cmd:  powershell -c "irm https://raw.githubusercontent.com/innoce9t/desktop-cards/main/install.ps1 | iex"
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $from = 'https://github.com/innoce9t/desktop-cards/releases/latest/download'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\MyFences'
    $exe = Join-Path $folder 'MyFences.exe'
    $new = Join-Path $folder 'MyFences.new.exe'
    try {
        if (-not [Environment]::Is64BitOperatingSystem) { throw 'Desktop Cards needs 64-bit Windows.' }
        Write-Host 'Downloading Desktop Cards...'
        New-Item -ItemType Directory -Force $folder | Out-Null
        Invoke-WebRequest "$from/MyFences.exe" -OutFile $new -UseBasicParsing
        $sum = Join-Path $folder 'MyFences.sha256'
        Invoke-WebRequest "$from/MyFences.exe.sha256" -OutFile $sum -UseBasicParsing
        $want = ((Get-Content $sum -Raw).Trim() -split '\s+')[0]
        Remove-Item $sum
        if ((Get-FileHash $new -Algorithm SHA256).Hash -ne $want) { throw 'The download is damaged. Please try again.' }

        # Close a copy that is running, so it puts the desktop icons back first.
        $quit = Start-Process $new '--quit' -PassThru -Wait
        if ($quit.ExitCode -ne 0) { throw 'Desktop Cards is still running. Exit it from the tray and try again.' }
        Move-Item -Force $new $exe

        # The app was called My Fences before.
        $programs = [Environment]::GetFolderPath('Programs')
        $before = Join-Path $programs 'My Fences.lnk'
        if (Test-Path $before) { Remove-Item $before }
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut((Join-Path $programs 'Desktop Cards.lnk'))
        $link.TargetPath = $exe
        $link.WorkingDirectory = $folder
        $link.Save()

        # Where Windows starts an older copy at sign-in, start this one instead.
        $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
        if ((Get-ItemProperty $run).PSObject.Properties['MyFencesV1']) {
            Set-ItemProperty $run MyFencesV1 "`"$exe`""
        }
        Start-Process $exe
        Write-Host 'Desktop Cards is installed and running. Right-drag on your desktop to draw a card.' -ForegroundColor Green
        Write-Host 'Press Ctrl+Alt+F for the dashboard; Start with Windows is under Settings.'
    } catch {
        if (Test-Path $new) { Remove-Item $new -Force -ErrorAction SilentlyContinue }
        Write-Host "Desktop Cards was not installed: $($_.Exception.Message)" -ForegroundColor Red
    }
}
