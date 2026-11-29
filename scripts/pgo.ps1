$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

rustup component add llvm-tools-preview | Out-Null
$sysroot = (rustc --print sysroot).Trim()
$hostLine = (rustc -vV | Select-String "^host:")
$hostTriple = $hostLine.ToString().Split(":")[1].Trim()
if ($hostTriple -notlike "*-msvc") {
    Write-Error "PGO no Windows exige a toolchain MSVC (a GNU nao tem profiler runtime). Instale stable-x86_64-pc-windows-msvc e o Visual Studio Build Tools."
    exit 1
}
$llvm = Join-Path $sysroot "lib\rustlib\$hostTriple\bin\llvm-profdata.exe"
if (-not (Test-Path $llvm)) {
    throw "llvm-profdata nao encontrado em $llvm"
}

$prof = Join-Path $root "target\pgo"
Remove-Item -Recurse -Force $prof -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $prof | Out-Null

$env:RUSTFLAGS = "-Cprofile-generate=$prof"
cargo build --release --bins

& (Join-Path $root "target\release\hashimemo.exe") list | Out-Null
& (Join-Path $root "target\release\hashimemo.exe") search hashimemo | Out-Null
$env:HASHIMEMO_PGO_SECONDS = "6"
& (Join-Path $root "target\release\hashimemo-app.exe")
Remove-Item Env:HASHIMEMO_PGO_SECONDS

$merged = Join-Path $prof "merged.profdata"
& $llvm merge -o $merged $prof

$env:RUSTFLAGS = "-Cprofile-use=$merged -Cllvm-args=-pgo-warn-missing-function"
cargo build --release --bins
Remove-Item Env:RUSTFLAGS

& (Join-Path $PSScriptRoot "package.ps1")
Write-Host "PGO concluido"
