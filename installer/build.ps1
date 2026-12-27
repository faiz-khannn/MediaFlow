# Builds both programs, then the installer.
Set-Location (Split-Path $PSScriptRoot)
cargo test
if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "Engine build failed" }
Push-Location gui
cargo build --release
$code = $LASTEXITCODE
Pop-Location
if ($code -ne 0) { throw "Window build failed" }

$iscc = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Install Inno Setup 6 from jrsoftware.org, then run this again" }
$version = if ($env:VERSION) { $env:VERSION } else { "0.3.0" }
& $iscc "/DVersion=$version" installer\MediaFlow.iss
if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }
Write-Host "Installer: installer\output\MediaFlow-Setup.exe"
