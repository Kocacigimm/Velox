# Registers the Velox native messaging host for Chrome/Edge/Brave/Firefox.
#
# Usage (from the repository root):
#   powershell -ExecutionPolicy Bypass -File scripts\install-native-host.ps1 -ChromeExtensionId <ID>
#
# The Chrome extension id is shown on chrome://extensions after loading the
# unpacked extension. Firefox uses the fixed id "velox@velox.local".
param(
    [string]$ChromeExtensionId = "lmgihhhpbbkhhclpifbknbddjjeagbfg",
    [string]$HostName = "com.velox.downloadmanager"
)

$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $projectRoot "target\release\velox-native-host.exe"
if (-not (Test-Path $exe)) {
    $exe = Join-Path $projectRoot "target\debug\velox-native-host.exe"
}
if (-not (Test-Path $exe)) {
    throw "velox-native-host.exe bulunamadı. Önce: cargo build -p velox-native-host --release"
}

$manifestDir = Join-Path $env:LOCALAPPDATA "Velox\native-host"
New-Item -ItemType Directory -Force $manifestDir | Out-Null

# Browsers need UTF-8 without a BOM; Windows PowerShell's -Encoding UTF8 adds one.
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$chromeManifestPath = Join-Path $manifestDir "$HostName.json"
$chromeJson = @{
    name            = $HostName
    description     = "Velox Download Manager native host"
    path            = $exe
    type            = "stdio"
    allowed_origins = @("chrome-extension://$ChromeExtensionId/")
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($chromeManifestPath, $chromeJson, $utf8NoBom)

$firefoxManifestPath = Join-Path $manifestDir "$HostName.firefox.json"
$firefoxJson = @{
    name               = $HostName
    description        = "Velox Download Manager native host"
    path               = $exe
    type               = "stdio"
    allowed_extensions = @("velox@velox.local")
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($firefoxManifestPath, $firefoxJson, $utf8NoBom)

foreach ($browser in @(
    "Google\Chrome",
    "Microsoft\Edge",
    "BraveSoftware\Brave-Browser",
    "Chromium"
)) {
    $key = "HKCU:\Software\$browser\NativeMessagingHosts\$HostName"
    New-Item -Path $key -Force | Out-Null
    Set-ItemProperty -Path $key -Name "(default)" -Value $chromeManifestPath
}

$ffKey = "HKCU:\Software\Mozilla\NativeMessagingHosts\$HostName"
New-Item -Path $ffKey -Force | Out-Null
Set-ItemProperty -Path $ffKey -Name "(default)" -Value $firefoxManifestPath

Write-Host "Native host kaydedildi:"
Write-Host "  Host exe     : $exe"
Write-Host "  Chrome manifest : $chromeManifestPath"
Write-Host "  Firefox manifest: $firefoxManifestPath"
Write-Host "Chrome extension id: $ChromeExtensionId"
