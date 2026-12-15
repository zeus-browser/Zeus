# Build a strictly local-only Windows NSIS installer for Zeus Native QA
# (app.zeus.native-qa, includes Owner QA MCP Bridge, updater disabled).
# NEVER distribute or publish this QA installer publicly.
[CmdletBinding()]
param(
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$configPath = Join-Path $repo 'desktop\tauri.zeus-qa.conf.json'
$configRaw = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8
$config = $configRaw | ConvertFrom-Json

if ($config.identifier -ne 'app.zeus.native-qa' -or
    $config.productName -ne 'Zeus Native QA' -or
    $config.build.devUrl -ne $null -or
    @($config.plugins.updater.endpoints).Count -ne 0) {
    throw 'desktop/tauri.zeus-qa.conf.json failed Zeus Native QA isolation check. Refusing to build.'
}

$vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat'
if (-not (Test-Path -LiteralPath $vs -PathType Leaf)) {
    throw "MSVC Build Tools not found at: $vs"
}

$target = Join-Path $repo 'target\zeus-qa'
$oldConfig = $env:TAURI_CONFIG
$oldTarget = $env:CARGO_TARGET_DIR

Push-Location -LiteralPath $repo
try {
    $env:TAURI_CONFIG = $configRaw
    $env:CARGO_TARGET_DIR = $target

    Write-Host '[1/2] Building Zeus main and onboarding frontends...' -ForegroundColor Cyan
    $vite = Join-Path $repo 'frame\node_modules\.bin\vite.cmd'
    Push-Location -LiteralPath (Join-Path $repo 'frame')
    try {
        & $vite build
        if ($LASTEXITCODE -ne 0) { throw 'Zeus main frontend build failed.' }
        & $vite build --config vite.onboarding.config.ts
        if ($LASTEXITCODE -ne 0) { throw 'Zeus onboarding frontend build failed.' }
    } finally {
        Pop-Location
    }

    Write-Host '[2/2] Building local-only Zeus Native QA NSIS installer (release)...' -ForegroundColor Cyan
    $tauriCmd = 'call "' + $vs + '" -arch=x64 >nul && cd /d "' + (Join-Path $repo 'desktop') + '" && npx --yes @tauri-apps/cli@2 build --config "' + $configPath + '" --features zeus-native-qa --bundles nsis -- --locked'
    & cmd.exe /d /c $tauriCmd
    if ($LASTEXITCODE -ne 0) { throw 'Tauri QA NSIS build failed.' }

    $nsisDir = Join-Path $target 'release\bundle\nsis'
    $setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter 'Zeus Native QA_*_*-setup.exe' |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $setupExe) {
        throw "Expected QA NSIS installer not found in $nsisDir"
    }

    Write-Host ''
    Write-Host '=== Local Zeus Native QA Installer Complete (DO NOT DISTRIBUTE PUBLICLY) ===' -ForegroundColor Green
    Write-Host "QA Installer : $($setupExe.FullName)"
    if ($Install) {
        Write-Host 'Launching QA installer...' -ForegroundColor Cyan
        Start-Process -FilePath $setupExe.FullName
    }
} finally {
    $env:TAURI_CONFIG = $oldConfig
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
