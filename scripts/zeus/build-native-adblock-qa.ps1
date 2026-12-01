# Build the real, strictly isolated Zeus Native QA browser with embedded
# site adapters. The script never starts the application or touches profiles.
[CmdletBinding()]
param([switch]$Optimized)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$configPath = Join-Path $repo 'desktop\tauri.zeus-qa.conf.json'
$config = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8 | ConvertFrom-Json
if ($config.identifier -ne 'app.zeus.native-qa' -or
    $config.productName -ne 'Zeus Native QA' -or
    $config.build.devUrl -ne $null -or
    @($config.plugins.updater.endpoints).Count -ne 0) {
    throw 'The isolated Zeus Native QA configuration is not valid. Refusing to build.'
}

$target = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
$exe = Join-Path $target 'debug\zephium-desktop.exe'
$running = @(Get-Process -Name 'zephium-desktop' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $exe })
if ($running.Count -gt 0) {
    throw "Close the existing Zeus Native QA process before rebuilding: $exe"
}

$oldConfig = $env:TAURI_CONFIG
$oldTarget = $env:CARGO_TARGET_DIR
$oldOptLevel = $env:CARGO_PROFILE_DEV_OPT_LEVEL
Push-Location -LiteralPath $repo
try {
    $env:TAURI_CONFIG = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8
    $env:CARGO_TARGET_DIR = $target
    if ($Optimized) {
        # Keep Cargo's debug profile identity required by the QA build guard.
        $env:CARGO_PROFILE_DEV_OPT_LEVEL = '2'
    }

    # The exact, locked frontend is embedded by the release/custom-protocol
    # build. The onboarding target is a separate first-party frontend.
    & corepack pnpm -C frame exec vite build
    if ($LASTEXITCODE -ne 0) { throw 'Zeus main frontend build failed.' }
    & corepack pnpm -C frame exec vite build --config vite.onboarding.config.ts
    if ($LASTEXITCODE -ne 0) { throw 'Zeus onboarding build failed.' }

    $vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat'
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $vs) -or -not (Test-Path -LiteralPath $cargo)) {
        throw 'The pinned MSVC Build Tools / Cargo environment is missing.'
    }
    $cmd = 'call "' + $vs + '" -arch=x64 >nul && "' + $cargo + '" build -p zephium-desktop --features zeus-native-qa --locked'
    & cmd.exe /d /c $cmd
    if ($LASTEXITCODE -ne 0) { throw 'The native Zeus QA build failed.' }
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw 'Cargo exited successfully without the expected QA executable.'
    }
    Write-Host ('Build complete. QA executable: ' + $exe)
    Write-Host 'Run the executable manually after reviewing the QA profile and version.'
} finally {
    $env:TAURI_CONFIG = $oldConfig
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:CARGO_PROFILE_DEV_OPT_LEVEL = $oldOptLevel
    Pop-Location
}
