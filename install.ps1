& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = if ($env:RENTECSNOW_REPO) { $env:RENTECSNOW_REPO } else { 'RentecDerek/RentecSnow' }
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\RentecSnow'
    $program = Join-Path $folder 'rentecsnow.exe'
    $fresh = Join-Path $folder 'rentecsnow.download'

    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Write-Host "RentecSnow: downloading from github.com/$repo"
    Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/$repo/releases/latest/download/rentecsnow.exe" -OutFile $fresh
    if ((Get-Item $fresh).Length -lt 100000) {
        Remove-Item $fresh -Force
        throw 'RentecSnow: the download is incomplete'
    }

    $running = { Get-Process rentecsnow -ErrorAction SilentlyContinue | Where-Object { $_.Threads.Count -gt 0 } }
    if (& $running) {
        if (Test-Path $program) {
            Start-Process -FilePath $program -ArgumentList '--quit' -Wait
        }
        $deadline = (Get-Date).AddSeconds(4)
        while ((& $running) -and (Get-Date) -lt $deadline) {
            Start-Sleep -Milliseconds 200
        }
        & $running | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 300
    }

    Move-Item -Force $fresh $program
    Start-Process -FilePath $program -WorkingDirectory $folder
    Write-Host "RentecSnow: installed in $folder and running."
    Write-Host 'RentecSnow: right-click the snowflake icon near the clock (it may be under the ^ arrow) to pause it, change settings, start it with Windows, or quit.'
    Write-Host 'RentecSnow: run this command again to update.'
}
