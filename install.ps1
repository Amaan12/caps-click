param(
    [string]$Repo = "Amaan12/caps-click",
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"

$InstallDir = Join-Path $env:LOCALAPPDATA "CapsClick"
$ExePath = Join-Path $InstallDir "caps-click.exe"
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$AppName = "CapsClick"

# Stop running instance if present
Get-Process -Name "caps-click" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 300

if ($Uninstall) {
    Remove-ItemProperty -Path $RunKey -Name $AppName -ErrorAction SilentlyContinue
    if (Test-Path $InstallDir) {
        Remove-Item -Path $InstallDir -Recurse -Force
    }
    Write-Host "CapsClick uninstalled and removed from startup." -ForegroundColor Green
    return
}

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

$DownloadUrl = "https://github.com/$Repo/releases/latest/download/caps-click.exe"
Write-Host "Downloading $DownloadUrl..."
Invoke-WebRequest -Uri $DownloadUrl -OutFile $ExePath -UseBasicParsing

# Register boot startup
Set-ItemProperty -Path $RunKey -Name $AppName -Value "`"$ExePath`""

# Launch immediately in background
Start-Process -FilePath $ExePath

Write-Host "CapsClick installed to $ExePath and added to startup." -ForegroundColor Green
