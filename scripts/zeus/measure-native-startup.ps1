# Windows Zeus Native QA startup benchmark. No ordinary Zephium profile or
# browser credentials are inspected. An existing QA instance is never killed.
param(
    [ValidateRange(1, 4)][int]$Runs = 2,
    [switch]$CloseExistingQa,
    # Explicitly authorize a hard stop only for the checked, isolated QA exe
    # when its normal CloseRequested path does not finish in 15 seconds.
    [switch]$ForceStuckQa
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$config = Get-Content -LiteralPath (Join-Path $repo 'desktop\tauri.zeus-qa.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ($config.identifier -ne 'app.zeus.native-qa' -or $config.productName -ne 'Zeus Native QA') {
    throw 'Refusing to measure outside the isolated Zeus Native QA configuration.'
}
$exe = Join-Path $env:TEMP 'zeus-cargo-ascii-target\debug\zephium-desktop.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing QA executable: $exe" }

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ZeusQaWindowProbe {
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr handle);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
'@ -ErrorAction Stop

function FindQaProcesses {
    @(Get-Process -Name 'zephium-desktop' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and [string]::Equals($_.Path, $exe, [StringComparison]::OrdinalIgnoreCase) })
}
function CloseQa([System.Diagnostics.Process]$p) {
    $p.Refresh()
    if ($p.HasExited) { return }
    $window = $p.MainWindowHandle
    if ($window -eq [IntPtr]::Zero -or $window -eq [ZeusQaWindowProbe]::GetForegroundWindow()) {
        throw 'Refusing to close a headless or foreground QA window. Minimize it first.'
    }
    $closeWatch = [Diagnostics.Stopwatch]::StartNew()
    $requested = $p.CloseMainWindow()
    # The native app's shutdown coordinator explicitly allows up to 30 s of
    # bounded cleanup. 6/15 s would misclassify a legitimate shutdown as hung.
    if ($requested -and $p.WaitForExit(35000)) {
        Write-Output "Isolated QA closed normally in $($closeWatch.ElapsedMilliseconds) ms"
        return
    }
    if (-not $ForceStuckQa) {
        throw "QA did not close within its native cleanup budget (requested=$requested, elapsed_ms=$($closeWatch.ElapsedMilliseconds)). No forced termination was attempted."
    }
    # Revalidate path and foreground *after* the grace period. Never kill any
    # other Zephium process or active window. This can discard QA-only state.
    $p.Refresh()
    if (-not $p.HasExited) {
        if (-not [string]::Equals($p.Path, $exe, [StringComparison]::OrdinalIgnoreCase) -or
            $p.MainWindowHandle -eq [IntPtr]::Zero -or
            $p.MainWindowHandle -eq [ZeusQaWindowProbe]::GetForegroundWindow()) {
            throw 'QA identity or foreground changed; refusing forced termination.'
        }
        Write-Warning "Isolated QA process $($p.Id) ignored CloseRequested; terminating only this verified QA process."
        $p.Kill()
        if (-not $p.WaitForExit(5000)) { throw 'Isolated QA failed to terminate.' }
    }
}

$existing = @(FindQaProcesses)
if ($existing.Count -gt 0 -and -not $CloseExistingQa) {
    throw 'Zeus Native QA is already running. Close it manually, or explicitly use -CloseExistingQa (never force-kills).'
}
foreach ($process in $existing) { CloseQa $process }

$oldTrace = $env:ZEUS_STARTUP_TRACE
$results = @()
try {
    $env:ZEUS_STARTUP_TRACE = '1'
    for ($run = 1; $run -le $Runs; $run++) {
        if ((FindQaProcesses).Count -gt 0) { throw 'Unexpected concurrent QA process; refusing new launch.' }
        $stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMdd-HHmmss-fff')
        $stdout = Join-Path $env:TEMP "zeus-startup-$stamp-$run.stdout.log"
        $stderr = Join-Path $env:TEMP "zeus-startup-$stamp-$run.stderr.log"
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -WindowStyle Minimized `
            -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
        $visibleMs = $null
        $readyMs = $null
        $rawStartupMs = $null
        while ($watch.Elapsed.TotalSeconds -lt 75) {
            $p.Refresh()
            if ($p.HasExited) { throw "QA exited before the browser became ready (exit code $($p.ExitCode)). Review $stderr" }
            $window = $p.MainWindowHandle
            if ($null -eq $visibleMs -and $window -ne [IntPtr]::Zero -and
                [ZeusQaWindowProbe]::IsWindowVisible($window)) {
                $visibleMs = [int]$watch.ElapsedMilliseconds
            }
            # MainWindowHandle becomes visible before WebView2 has rendered
            # usable browser chrome. The own application readiness marker is
            # the primary latency metric, not the early Win32 window handle.
            $stdoutLines = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue)
            $stderrLines = @(Get-Content -LiteralPath $stderr -ErrorAction SilentlyContinue)
            $readyLine = @($stdoutLines | Where-Object { $_ -match '^ZEUS_QA_STARTUP phase=chrome-window-shown elapsed_ms=\d+' } | Select-Object -Last 1)
            if ($readyLine.Count -eq 0) {
                $readyLine = @($stderrLines | Where-Object { $_ -match 'startup: main document initialized and window shown after \d+ ms' } | Select-Object -Last 1)
            }
            if ($readyLine.Count -gt 0) {
                $readyMs = [int]$watch.ElapsedMilliseconds
                $rawStartupMs = [int]([regex]::Match($readyLine[0], '(?:elapsed_ms=|shown after )(\d+)').Groups[1].Value)
                break
            }
            Start-Sleep -Milliseconds 25
        }
        if ($null -eq $readyMs) { throw "QA did not report browser chrome readiness in 75 seconds. Review $stdout and $stderr" }
        Start-Sleep -Milliseconds 400
        $stages = @(Get-Content -LiteralPath $stdout -ErrorAction SilentlyContinue | Where-Object { $_ -match '^ZEUS_QA_STARTUP ' })
        $shown = @($stages | Where-Object { $_ -match 'phase=chrome-window-shown ' } | Select-Object -Last 1)
        $results += [pscustomobject]@{
            Run = $run
            ProcessToVisibleMs = $visibleMs
            ProcessToReadyMs = $readyMs
            AppToShownMs = $rawStartupMs
            Stages = $stages.Count
            Stdout = $stdout
            Stderr = $stderr
        }
        Write-Output "--- run $run ---"
        Write-Output ($stages -join "`n")
        CloseQa $p
    }
} finally {
    $env:ZEUS_STARTUP_TRACE = $oldTrace
}
$results | Format-Table Run,ProcessToVisibleMs,ProcessToReadyMs,AppToShownMs,Stages -AutoSize
$results | Select-Object Run,ProcessToVisibleMs,ProcessToReadyMs,AppToShownMs,Stages,Stdout,Stderr |
    ConvertTo-Json -Depth 3 | Write-Output
