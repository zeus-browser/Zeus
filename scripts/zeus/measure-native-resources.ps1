# Read-only memory snapshot of the isolated Zeus Native QA process family.
# No browser navigation, profile access, page inspection or process control.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$config = Get-Content -LiteralPath (Join-Path $repo 'desktop\tauri.zeus-qa.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ($config.identifier -ne 'app.zeus.native-qa' -or $config.productName -ne 'Zeus Native QA') {
    throw 'Resource sampling requires the isolated Zeus Native QA configuration.'
}
$exe = Join-Path $env:TEMP 'zeus-cargo-ascii-target\debug\zephium-desktop.exe'
$roots = @(Get-Process -Name 'zephium-desktop' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and [string]::Equals($_.Path, $exe, [StringComparison]::OrdinalIgnoreCase) })
if ($roots.Count -ne 1) { throw "Expected exactly one running isolated Zeus Native QA process; observed $($roots.Count)." }
$rootProcess = $roots[0]
$tree = @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" |
    Select-Object ProcessId, ParentProcessId)
$owners = [System.Collections.Generic.HashSet[uint32]]::new()
$null = $owners.Add([uint32]$rootProcess.Id)
$descendants = [System.Collections.Generic.HashSet[uint32]]::new()
do {
    $grew = $false
    foreach ($item in $tree) {
        $id = [uint32]$item.ProcessId
        if ($owners.Contains([uint32]$item.ParentProcessId) -and $descendants.Add($id)) {
            $null = $owners.Add($id)
            $grew = $true
        }
    }
} while ($grew)

$rootProcess.Refresh()
$appWorkingSet = [long]$rootProcess.WorkingSet64
$childWorkingSet = [long]0
$childCount = 0
foreach ($id in $descendants) {
    $child = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($null -eq $child -or $child.ProcessName -ne 'msedgewebview2') { continue }
    $childWorkingSet += [long]$child.WorkingSet64
    $childCount++
}
$result = [ordered]@{
    kind = 'isolated-zeus-native-qa-snapshot'
    observed_at = (Get-Date).ToUniversalTime().ToString('o')
    browser_memory_mib = [math]::Round($appWorkingSet / 1MB, 1)
    webview2_child_count = $childCount
    webview2_memory_mib = [math]::Round($childWorkingSet / 1MB, 1)
    total_working_set_mib = [math]::Round(($appWorkingSet + $childWorkingSet) / 1MB, 1)
    note = 'One live snapshot only; shared pages, GPU allocations, tab count and CPU rate are not included. Not comparable with Chrome without matched conditions.'
}
$result | ConvertTo-Json -Depth 2
