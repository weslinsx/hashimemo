param([string]$Version)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $Version) {
    $match = Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "([^"]+)"'
    $Version = $match.Matches[0].Groups[1].Value
}

$release = Join-Path $root "release"
New-Item -ItemType Directory -Force $release | Out-Null

Write-Host "Compilando $Version..."
cargo build --release --locked --bins

$src = Join-Path $root "target\release"
$nsis = Join-Path $root "tools\nsis\nsis-3.11\makensis.exe"
$wix = Join-Path $root "tools\wix"

if (Test-Path $nsis) {
    Write-Host "Gerando instalador NSIS..."
    & $nsis "/DVERSION=$Version" "/DSRC=$src" "/DOUT=$release\HashiMemo_${Version}_x64_setup.exe" (Join-Path $root "packaging\windows\installer.nsi")
    if ($LASTEXITCODE -ne 0) { throw "makensis falhou" }
} else {
    Write-Warning "NSIS nao encontrado em tools; instalador .exe nao gerado"
}

if (Test-Path (Join-Path $wix "candle.exe")) {
    Write-Host "Gerando MSI..."
    $obj = Join-Path $root "target\wix"
    New-Item -ItemType Directory -Force $obj | Out-Null
    & (Join-Path $wix "candle.exe") "-dVersion=$Version" "-dSourceRoot=$src" "-out" (Join-Path $obj "product.wixobj") (Join-Path $root "packaging\windows\product.wxs")
    if ($LASTEXITCODE -ne 0) { throw "candle falhou" }
    & (Join-Path $wix "light.exe") "-sice:ICE64" "-out" (Join-Path $release "HashiMemo_${Version}_x64.msi") (Join-Path $obj "product.wixobj")
    if ($LASTEXITCODE -ne 0) { throw "light falhou" }
} else {
    Write-Warning "WiX nao encontrado em tools; MSI nao gerado"
}

& (Join-Path $PSScriptRoot "package.ps1") -Version $Version
