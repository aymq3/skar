#Requires -Version 5.1
$ErrorActionPreference = "Stop"
$ProjectDir = Split-Path -Parent $PSScriptRoot
Push-Location $ProjectDir
Write-Host "==> Building native Windows 10/11 release binary (zero Electron bloat)..."
cargo build --release
$Exe = Join-Path $ProjectDir "target\release\skar.exe"
$SizeMB = [math]::Round((Get-Item $Exe).Length / 1MB, 2)
Write-Host "==> Built: $Exe ($SizeMB MB)"
Pop-Location
