#Requires -Version 5.1
<#
.SYNOPSIS
    Completely uninstalls Skar and purges all related files, caches, shortcuts, and registry entries on Windows.

.PARAMETER KeepDownloads
    Keep files received via Wi-Fi QR Share in %USERPROFILE%\Downloads\Skar-Received.

.PARAMETER CleanBuild
    Also remove the local Cargo build output directory (target\) if run from the source folder.
#>
param(
    [switch]$KeepDownloads,
    [switch]$CleanBuild
)

$ErrorActionPreference = "Continue"

Write-Host "==> Uninstalling Skar (full purge)..." -ForegroundColor Cyan

# 1. Stop any running Skar processes
$procs = Get-Process -Name "skar" -ErrorAction SilentlyContinue
if ($procs) {
    Write-Host "==> Stopping running Skar process(es)..."
    $procs | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
}

# 2. Remove Windows Autostart registry entry (HKCU Run)
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if (Get-ItemProperty -Path $runKey -Name "Skar" -ErrorAction SilentlyContinue) {
    Remove-ItemProperty -Path $runKey -Name "Skar" -Force -ErrorAction SilentlyContinue
    Write-Host "==> Removed autostart registry entry ($runKey\Skar)"
}

# 3. Remove shortcuts (Start Menu, Startup folder, Desktop)
$shortcuts = @(
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Skar.lnk"),
    (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Startup\Skar.lnk"),
    (Join-Path $env:USERPROFILE "Desktop\Skar.lnk")
)
foreach ($lnk in $shortcuts) {
    if (Test-Path -LiteralPath $lnk) {
        Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue
        Write-Host "==> Removed shortcut: $lnk"
    }
}

# Take Skar's hooks out of the connected agents before its program goes away
$skarExe = Join-Path $env:LOCALAPPDATA "Skar\skar.exe"
if (Test-Path -LiteralPath $skarExe) {
    Start-Process -FilePath $skarExe -ArgumentList "--disconnect-agents" -Wait -WindowStyle Hidden
}

# 4. Purge installed binary, cache, and config directories
$dirsToPurge = @(
    (Join-Path $env:LOCALAPPDATA "Skar"),
    (Join-Path $env:APPDATA "skar")
)
if (-not $KeepDownloads) {
    $dirsToPurge += (Join-Path $env:USERPROFILE "Downloads\Skar-Received")
}
foreach ($dir in $dirsToPurge) {
    if (Test-Path -LiteralPath $dir) {
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "==> Purged directory: $dir"
    }
}

# 5. Purge any Skar temporary files in %TEMP%
$tempMatches = Get-ChildItem -Path $env:TEMP -Filter "skar*" -ErrorAction SilentlyContinue
foreach ($item in $tempMatches) {
    Remove-Item -LiteralPath $item.FullName -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "==> Purged temp item: $($item.FullName)"
}

# 6. Optionally remove local Cargo target\ build artifacts
if ($CleanBuild) {
    $projectDir = Split-Path -Parent $PSScriptRoot
    $targetDir = Join-Path $projectDir "target"
    if (Test-Path -LiteralPath $targetDir) {
        Remove-Item -LiteralPath $targetDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host "==> Purged build directory: $targetDir"
    }
}

Write-Host ""
Write-Host "==> Skar has been completely uninstalled and all related files have been purged." -ForegroundColor Green
