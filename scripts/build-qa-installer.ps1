# Build local-only Windows NSIS installer for Zeus Native QA V2.0 (app.zeus.native-qa)
# Includes the localhost Owner QA MCP Bridge (--features qa-bridge).
# NEVER distribute or publish this QA installer publicly.
[CmdletBinding()]
param(
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$configPath = Join-Path $repo 'app\tauri.qa.conf.json'
$vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat'
if (-not (Test-Path -LiteralPath $vs -PathType Leaf)) {
    throw "MSVC Build Tools not found at: $vs"
}

$target = Join-Path $repo 'target\zeus-qa'
$oldTarget = $env:CARGO_TARGET_DIR

Push-Location -LiteralPath $repo
try {
    $env:CARGO_TARGET_DIR = $target

    Write-Host '[1/2] Building Zeus V2 frontend...' -ForegroundColor Cyan
    npm --prefix (Join-Path $repo 'ui') run build
    if ($LASTEXITCODE -ne 0) { throw 'Zeus V2 frontend build failed.' }

    Write-Host '[2/2] Building local-only Zeus Native QA NSIS installer (release, qa-bridge)...' -ForegroundColor Cyan
    $cmd = 'call "' + $vs + '" -arch=x64 >nul && cd /d "' + (Join-Path $repo 'app') + '" && npx --yes @tauri-apps/cli@2 build --config "' + $configPath + '" --features qa-bridge --bundles nsis -- --locked'
    & cmd.exe /d /c $cmd
    if ($LASTEXITCODE -ne 0) { throw 'Tauri QA NSIS build failed.' }

    $nsisDir = Join-Path $target 'release\bundle\nsis'
    $setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter 'Zeus Native QA_*_*-setup.exe' |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $setupExe) { throw "QA NSIS installer not found in $nsisDir" }

    $hash = (Get-FileHash -LiteralPath $setupExe.FullName -Algorithm SHA256).Hash
    Write-Host "Built: $($setupExe.FullName)" -ForegroundColor Green
    Write-Host "SHA256: $hash" -ForegroundColor Green

    if ($Install) {
        Start-Process -FilePath $setupExe.FullName
    }
} finally {
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
