# Builds Thoren Browser and its installer, and collects them in .\dist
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
    cargo test -p thoren-core -p thoren-browser
    if ($LASTEXITCODE -ne 0) { throw "Tests failed." }
}

Write-Host "== Building Thoren Browser" -ForegroundColor Cyan
# First, so the setup program can carry it (see crates/thoren-browser-setup/build.rs).
cargo build --release -p thoren-browser
if ($LASTEXITCODE -ne 0) { throw "Browser build failed." }

Write-Host "== Building the setup program" -ForegroundColor Cyan
# The uninstaller first, for the same reason.
cargo build --release -p thoren-browser-setup --bin thoren-browser-uninstall
if ($LASTEXITCODE -ne 0) { throw "Uninstaller build failed." }
cargo build --release -p thoren-browser-setup --bin thoren-browser-setup
if ($LASTEXITCODE -ne 0) { throw "Setup build failed." }

$dist = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force $dist | Out-Null
Copy-Item "target\release\thoren-browser.exe" (Join-Path $dist "ThorenBrowser.exe") -Force
Copy-Item "target\release\thoren-browser-setup.exe" (Join-Path $dist "ThorenBrowserSetup.exe") -Force

Write-Host "== Done" -ForegroundColor Green
Get-ChildItem $dist | Select-Object Name, @{ n = "Size (MB)"; e = { [math]::Round($_.Length / 1MB, 1) } } | Format-Table -AutoSize
