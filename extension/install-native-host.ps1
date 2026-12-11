# Registers the GeekNet_Cashier native messaging host for Chrome (current user only).
# Usage: powershell -ExecutionPolicy Bypass -File install-native-host.ps1 -ExtensionId <id> -HostExe "C:\Program Files\GeekNet_Cashier\geeknet-native-host.exe"
param(
  [Parameter(Mandatory=$true)][ValidatePattern('^[a-p]{32}$')][string]$ExtensionId,
  [Parameter(Mandatory=$true)][string]$HostExe
)
$ErrorActionPreference = "Stop"
if (-not (Test-Path $HostExe)) { throw "Host executable not found: $HostExe" }
$dir = Join-Path $env:LOCALAPPDATA "GeekNet_Cashier"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$manifest = @{
  name = "net.geeknet.cashier"
  description = "GeekNet_Cashier native host"
  path = $HostExe
  type = "stdio"
  allowed_origins = @("chrome-extension://$ExtensionId/")
} | ConvertTo-Json
$path = Join-Path $dir "net.geeknet.cashier.json"
Set-Content -Path $path -Value $manifest -Encoding UTF8
New-Item -Path "HKCU:\Software\Google\Chrome\NativeMessagingHosts\net.geeknet.cashier" -Force | Out-Null
Set-ItemProperty -Path "HKCU:\Software\Google\Chrome\NativeMessagingHosts\net.geeknet.cashier" -Name "(default)" -Value $path
Write-Host "Registered $path for extension $ExtensionId"
