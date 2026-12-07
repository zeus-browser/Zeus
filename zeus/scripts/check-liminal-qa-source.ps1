param(
  [switch]$Refresh,
  [string]$LiminalRoot = $env:ZEUS_LIMINAL_ROOT
)

$ErrorActionPreference = 'Stop'
$zeusProject = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$liminalProject = if (-not [string]::IsNullOrWhiteSpace($LiminalRoot)) {
  [System.IO.Path]::GetFullPath($LiminalRoot)
} else {
  [System.IO.Path]::GetFullPath((Join-Path $zeusProject '..'))
}
$targetRoot = Join-Path $zeusProject 'zeus\liminal-qa-extension'
$sourceManifest = Join-Path $liminalProject 'extension\manifest.json'

if (-not (Test-Path -LiteralPath $sourceManifest -PathType Leaf)) {
  if ($Refresh) {
    throw 'Refreshing the Zeus QA extension requires Liminal source. Set ZEUS_LIMINAL_ROOT or -LiminalRoot to a source checkout.'
  }
  Write-Output 'SKIP: External Liminal source unavailable (set ZEUS_LIMINAL_ROOT or -LiminalRoot to audit); committed zeus/liminal-qa-extension remains self-contained.'
  exit 0
}

$version = (Get-Content -LiteralPath $sourceManifest -Raw -Encoding UTF8 | ConvertFrom-Json).version
if ($version -ne '0.8.17.90') {
  throw "Expected reviewed Liminal source 0.8.17.90, found $version. Review new source and permissions before changing this QA payload."
}

$paths = @(
  'content\shared.js',
  'content\zeta.js',
  'content\prime.js',
  'content\prime-main.js',
  'lib\prime-sanitize-core.js'
)
function Replace-ReviewedLine([string]$text, [string]$old, [string]$new) {
  if (-not $text.Contains($old)) {
    throw "Pinned Liminal source structure changed. Review before refreshing this Zeus compatibility patch."
  }
  return $text.Replace($old, $new)
}
$different = @()
foreach ($relative in $paths) {
  $source = Join-Path (Join-Path $liminalProject 'extension') $relative
  $target = Join-Path $targetRoot $relative
  if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing Liminal source: $relative" }
  $expected = [System.IO.File]::ReadAllText($source)
  if ($relative -eq 'content\shared.js') {
    $expected = Replace-ReviewedLine $expected 'chrome.storage.onChanged.addListener(' "// Zeus WebView2 compatibility: this event may be absent in a limited runtime.`nchrome.storage?.onChanged?.addListener?.("
    $expected = Replace-ReviewedLine $expected '  report(event){chrome.runtime.sendMessage({type:"EVENT",event}).catch(()=>{});}' "  // A callback-only native runtime can return void instead of a Promise.`n  report(event){try{chrome.runtime?.sendMessage?.({type:`"EVENT`",event})?.catch?.(()=>{});}catch{}}"
  }
  if ($relative -eq 'content\zeta.js') {
    $expected = Replace-ReviewedLine $expected ' chrome.runtime.sendMessage({type:"SERVICE_DIAG_EVENT",service:"zeta",event}).catch(()=>{});' " // Diagnostics are optional; native extension APIs may be callback-only.`n try{chrome.runtime?.sendMessage?.({type:`"SERVICE_DIAG_EVENT`",service:`"zeta`",event})?.catch?.(()=>{});}catch{}"
  }
  if ($Refresh) {
    [System.IO.File]::WriteAllText($target, $expected, (New-Object System.Text.UTF8Encoding($false)))
  }
  if (-not (Test-Path -LiteralPath $target -PathType Leaf) -or
      $expected -cne [System.IO.File]::ReadAllText($target)) {
    $different += $relative
  }
}
$sourceLicense = Join-Path $liminalProject 'LICENSE'
$targetLicense = Join-Path $targetRoot 'LICENSE'
if (-not (Test-Path -LiteralPath $sourceLicense -PathType Leaf)) { throw 'Missing Liminal LICENSE' }
if ($Refresh) { Copy-Item -LiteralPath $sourceLicense -Destination $targetLicense -Force }
if (-not (Test-Path -LiteralPath $targetLicense -PathType Leaf) -or
    (Get-FileHash -LiteralPath $sourceLicense -Algorithm SHA256).Hash -ne
    (Get-FileHash -LiteralPath $targetLicense -Algorithm SHA256).Hash) {
  $different += 'LICENSE'
}
if ($different.Count -gt 0) {
  throw ('Local QA payload differs from reviewed Liminal 0.8.17.90 + native callback-compat adaptations: ' + ($different -join ', '))
}
Write-Output "PASS: Zeus Liminal QA payload matches pinned Liminal $version plus two reviewed native callback-compat changes (5 JS files + MIT LICENSE)."
if ($Refresh) {
  Write-Output 'Source copied. Review git diff and rerun native extension QA before accepting this refresh.'
}
