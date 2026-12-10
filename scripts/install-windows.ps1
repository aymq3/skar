#Requires -Version 5.1
param(
    [switch]$Autostart
)

$ErrorActionPreference = "Stop"
$LocalExe = Join-Path $PSScriptRoot "skar.exe"
$ProjectDir = Split-Path -Parent $PSScriptRoot
if (Test-Path $LocalExe) {
    $ExeSource = $LocalExe
} else {
    $ExeSource = Join-Path $ProjectDir "target\release\skar.exe"
}

if (-not (Test-Path $ExeSource)) {
    Write-Host "==> Building Skar (Windows release)..."
    Push-Location $ProjectDir
    cargo build --release
    Pop-Location
}

$InstallDir = Join-Path $env:LOCALAPPDATA "Skar"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$ExeDest = Join-Path $InstallDir "skar.exe"
Copy-Item $ExeSource $ExeDest -Force

# Install Start Menu Shortcut
$StartMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Skar.lnk"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($StartMenu)
$Shortcut.TargetPath = $ExeDest
$Shortcut.WorkingDirectory = $InstallDir
$Shortcut.IconLocation = "$ExeDest,0"
$Shortcut.Description = "Skar — Lightweight Native Dynamic Island HUD"
$Shortcut.Save()
Write-Host "==> Installed Start Menu shortcut: $StartMenu"

if ($Autostart) {
    Set-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" `
        -Name "Skar" -Value "`"$ExeDest`""
    Write-Host "==> Enabled Start with Windows (HKCU Run)"
}

Write-Host "==> Installed Skar to $ExeDest"
Write-Host "Launch from the Start Menu or run: `"$ExeDest`""
