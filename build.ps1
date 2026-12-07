# Builds Aeronix Browser and its installer, and collects them in .\dist
#   powershell -ExecutionPolicy Bypass -File build.ps1          build + test
#   powershell -ExecutionPolicy Bypass -File build.ps1 -SkipTests
param([switch]$SkipTests)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust is not installed. Get it from https://rustup.rs (choose the MSVC toolchain)."
}

if (-not $SkipTests) {
    Write-Host "== Running tests" -ForegroundColor Cyan
    cargo test -p aeronix-core -p aeronix-browser
    if ($LASTEXITCODE -ne 0) { throw "Tests failed." }
}

Write-Host "== Building Aeronix Browser" -ForegroundColor Cyan
# First, so the setup program can carry it (see crates/aeronix-browser-setup/build.rs).
cargo build --release -p aeronix-browser
if ($LASTEXITCODE -ne 0) { throw "Browser build failed." }

Write-Host "== Building the setup program" -ForegroundColor Cyan
# The uninstaller first, for the same reason.
cargo build --release -p aeronix-browser-setup --bin aeronix-browser-uninstall
if ($LASTEXITCODE -ne 0) { throw "Uninstaller build failed." }
cargo build --release -p aeronix-browser-setup --bin aeronix-browser-setup
if ($LASTEXITCODE -ne 0) { throw "Setup build failed." }

$dist = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item "target\release\aeronix-browser.exe" (Join-Path $dist "AeronixBrowser.exe") -Force
Copy-Item "target\release\aeronix-browser-setup.exe" (Join-Path $dist "AeronixBrowserSetup.exe") -Force

Write-Host "== Done" -ForegroundColor Green
Get-ChildItem $dist | Select-Object Name, @{ n = "Size (MB)"; e = { [math]::Round($_.Length / 1MB, 1) } } | Format-Table -AutoSize
