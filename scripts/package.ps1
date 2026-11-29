param([string]$Version)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not $Version) {
    $match = Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "([^"]+)"'
    $Version = $match.Matches[0].Groups[1].Value
}

$out = Join-Path $root "release"
New-Item -ItemType Directory -Force $out | Out-Null
$stage = Join-Path $root "target\portable"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item (Join-Path $root "target\release\hashimemo-app.exe") $stage
Copy-Item (Join-Path $root "target\release\hashimemo.exe") $stage
Copy-Item (Join-Path $root "LICENSE") $stage
Copy-Item (Join-Path $root "README.md") $stage

$zip = Join-Path $out "HashiMemo_${Version}_portable_x64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
$files = Get-ChildItem $out -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" -and ($_.Extension -in ".zip", ".exe", ".msi", ".AppImage", ".zst") }
$lines = foreach ($file in $files) {
    $h = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLower()
    "$h  $($file.Name)"
}
$lines | Set-Content (Join-Path $out "SHA256SUMS.txt") -Encoding ascii
Write-Host "Pacote: $zip"
