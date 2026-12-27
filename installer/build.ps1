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

# Inno Setup 6 or 7, wherever it was installed.
$iscc = @("${env:ProgramFiles(x86)}", "$env:ProgramFiles", "$env:LOCALAPPDATA\Programs") |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe"; "$_\Inno Setup 7\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Install Inno Setup from jrsoftware.org, then run this again" }
$version = if ($env:VERSION) { $env:VERSION } else { "0.3.0" }
& $iscc "/DVersion=$version" installer\MediaFlow.iss
if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }
Write-Host "Installer: installer\output\MediaFlow-Setup.exe"
