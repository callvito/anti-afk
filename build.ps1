$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$env:CARGO_HOME = Join-Path $root ".cargo"
$env:RUSTUP_HOME = Join-Path $root ".rustup"
$cargo = Join-Path $env:CARGO_HOME "bin\cargo.exe"
$binutils = Join-Path $root ".toolchains\mingw-binutils\bin"
if (Test-Path $binutils) {
    $env:Path = "$binutils;$env:Path"
}

if (-not (Test-Path $cargo)) {
    throw "Local Rust not found. Install stable-x86_64-pc-windows-gnu as described in README.md."
}

Push-Location $root
try {
    & $cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    & $cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    New-Item -ItemType Directory -Force -Path ".\dist" | Out-Null
    Copy-Item ".\target\release\anti-afk.exe" ".\dist\AntiAFK.exe" -Force
    Write-Host "Built: $root\dist\AntiAFK.exe"
}
finally {
    Pop-Location
}
