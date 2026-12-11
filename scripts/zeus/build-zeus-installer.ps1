# Build the standalone Zeus Stable Windows NSIS installer (app.zeus / Soph1yzzz)
# with minisign updater artifacts (.sig + latest.json) and SHA-256 checksum.
# Never commits or logs private signing keys/passwords and never publishes automatically.
[CmdletBinding()]
param(
    [string]$KeyPath = (Join-Path $env:USERPROFILE '.tauri\zeus-updater.key'),
    [string]$ReleaseNotes = 'Zeus Browser Windows release.'
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$configPath = Join-Path $repo 'desktop\tauri.zeus-release.conf.json'
$configRaw = Get-Content -LiteralPath $configPath -Raw -Encoding UTF8
$config = $configRaw | ConvertFrom-Json

if ($config.identifier -ne 'app.zeus' -or
    $config.productName -ne 'Zeus' -or
    $config.bundle.publisher -ne 'Soph1yzzz' -or
    $config.plugins.updater.endpoints[0] -ne 'https://github.com/zeus-browser/Zeus/releases/latest/download/latest.json') {
    throw 'desktop/tauri.zeus-release.conf.json failed Zeus Stable identity validation. Refusing to build.'
}

if (-not (Test-Path -LiteralPath $KeyPath -PathType Leaf)) {
    throw "Minisign private key not found at: $KeyPath"
}

$version = [string]$config.version
if ([string]::IsNullOrWhiteSpace($version)) {
    throw 'Missing version in desktop/tauri.zeus-release.conf.json'
}

$vs = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat'
if (-not (Test-Path -LiteralPath $vs -PathType Leaf)) {
    throw "MSVC Build Tools not found at: $vs"
}

$securePass = Read-Host -Prompt 'Enter TAURI_SIGNING_PRIVATE_KEY_PASSWORD (leave blank if none)' -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($securePass)
try {
    $plainPass = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
}

$target = Join-Path $env:TEMP 'zeus-cargo-ascii-target'
$oldConfig = $env:TAURI_CONFIG
$oldTarget = $env:CARGO_TARGET_DIR
$oldKey = $env:TAURI_SIGNING_PRIVATE_KEY
$oldPass = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD

Push-Location -LiteralPath $repo
try {
    $env:TAURI_CONFIG = $configRaw
    $env:CARGO_TARGET_DIR = $target
    $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -LiteralPath $KeyPath -Raw -Encoding UTF8).Trim()
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $plainPass

    Write-Host '[1/3] Building Zeus main and onboarding frontends...' -ForegroundColor Cyan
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

    Write-Host '[2/3] Building signed Zeus NSIS installer (release)...' -ForegroundColor Cyan
    $tauriCmd = 'call "' + $vs + '" -arch=x64 >nul && cd /d "' + (Join-Path $repo 'desktop') + '" && npx --yes @tauri-apps/cli@2 build --config "' + $configPath + '" --features zeus-native-product --bundles nsis -- --locked'
    & cmd.exe /d /c $tauriCmd
    if ($LASTEXITCODE -ne 0) { throw 'Tauri NSIS release build failed.' }

    Write-Host '[3/3] Generating latest.json and SHA-256 checksum...' -ForegroundColor Cyan
    $nsisDir = Join-Path $target 'release\bundle\nsis'
    $setupExe = Get-ChildItem -LiteralPath $nsisDir -Filter "Zeus_${version}_*-setup.exe" | Select-Object -First 1
    if (-not $setupExe) {
        throw "Expected NSIS installer not found in $nsisDir"
    }
    $sigFile = "$($setupExe.FullName).sig"
    if (-not (Test-Path -LiteralPath $sigFile -PathType Leaf)) {
        throw "Expected updater signature file not found at $sigFile"
    }

    $sigText = (Get-Content -LiteralPath $sigFile -Raw -Encoding UTF8).Trim()
    $sha256 = (Get-FileHash -LiteralPath $setupExe.FullName -Algorithm SHA256).Hash
    $tag = "v$version"
    $latestObj = [ordered]@{
        version   = $version
        notes     = $ReleaseNotes
        pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = [ordered]@{
            'windows-x86_64' = [ordered]@{
                signature = $sigText
                url       = "https://github.com/zeus-browser/Zeus/releases/download/$tag/$($setupExe.Name)"
            }
        }
    }
    $latestPath = Join-Path $nsisDir 'latest.json'
    $latestObj | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $latestPath -Encoding UTF8

    Write-Host ''
    Write-Host '=== Zeus Installer Build Complete ===' -ForegroundColor Green
    Write-Host "Installer : $($setupExe.FullName)"
    Write-Host "Signature : $sigFile"
    Write-Host "Manifest  : $latestPath"
    Write-Host "SHA-256   : $sha256"
    Write-Host ''
    Write-Host 'Next (after testing install/uninstall locally):' -ForegroundColor Yellow
    Write-Host "  gh release create $tag `"$($setupExe.FullName)`" `"$sigFile`" `"$latestPath`" --repo zeus-browser/Zeus --title `"Zeus $tag`" --notes `"SHA-256: $sha256`""
} finally {
    $plainPass = $null
    $env:TAURI_CONFIG = $oldConfig
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:TAURI_SIGNING_PRIVATE_KEY = $oldKey
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $oldPass
    Pop-Location
}
