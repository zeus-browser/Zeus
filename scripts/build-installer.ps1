# Build Public Release Windows NSIS installer for Zeus V2.0 (app.zeus)
# Excludes the localhost Owner QA MCP Bridge (--no-default-features).
# If TAURI_SIGNING_PRIVATE_KEY is set, also produces .sig and latest.json for in-app auto-updates.
[CmdletBinding()]
param(
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat'
if (-not (Test-Path -LiteralPath $vs -PathType Leaf)) {
    throw "MSVC Build Tools not found at: $vs"
}

$target = Join-Path $repo 'target\zeus-public'
$oldTarget = $env:CARGO_TARGET_DIR
$hasKey = -not [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY)

Push-Location -LiteralPath $repo
try {
    $env:CARGO_TARGET_DIR = $target

    Write-Host '[1/2] Building Zeus V2 frontend...' -ForegroundColor Cyan
    npm --prefix (Join-Path $repo 'ui') run build
    if ($LASTEXITCODE -ne 0) { throw 'Zeus V2 frontend build failed.' }

    $configOverride = ''
    if (-not $hasKey) {
        Write-Host 'Note: TAURI_SIGNING_PRIVATE_KEY not set — building unsigned NSIS installer (updater artifacts skipped).' -ForegroundColor Yellow
        $configOverride = ' --config "{\"bundle\":{\"createUpdaterArtifacts\":false}}"'
    }

    Write-Host '[2/2] Building Public Zeus NSIS installer (release, no qa-bridge)...' -ForegroundColor Cyan
    $cmd = 'call "' + $vs + '" -arch=x64 >nul && cd /d "' + (Join-Path $repo 'app') + '" && npx --yes @tauri-apps/cli@2 build --bundles nsis' + $configOverride + ' -- --no-default-features --locked'
    & cmd.exe /d /c $cmd
    if ($LASTEXITCODE -ne 0) { throw 'Tauri Public NSIS build failed.' }

    $nsisDir = Join-Path $target 'release\bundle\nsis'
    $setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter 'Zeus_*_*-setup.exe' |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $setupExe) { throw "NSIS installer not found in $nsisDir" }

    $hash = (Get-FileHash -LiteralPath $setupExe.FullName -Algorithm SHA256).Hash
    Write-Host "Built: $($setupExe.FullName)" -ForegroundColor Green
    Write-Host "SHA256: $hash" -ForegroundColor Green

    $sigPath = "$($setupExe.FullName).sig"
    if ($hasKey -and (Test-Path -LiteralPath $sigPath -PathType Leaf)) {
        $conf = Get-Content -LiteralPath (Join-Path $repo 'app\tauri.conf.json') -Raw | ConvertFrom-Json
        $ver = $conf.version
        $sig = (Get-Content -LiteralPath $sigPath -Raw).Trim()
        $latest = [ordered]@{
            version   = "v$ver"
            notes     = "Zeus v$ver"
            pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            platforms = @{
                'windows-x86_64' = @{
                    signature = $sig
                    url       = "https://github.com/zeus-browser/Zeus/releases/download/v$ver/$($setupExe.Name)"
                }
            }
        }
        $latestPath = Join-Path $nsisDir 'latest.json'
        $latest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $latestPath -Encoding UTF8
        Write-Host "Updater manifest: $latestPath" -ForegroundColor Green
    }

    if ($Install) {
        Start-Process -FilePath $setupExe.FullName
    }
} finally {
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
