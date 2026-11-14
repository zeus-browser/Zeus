# Owner-run wrapper: source-only GPT-6 Astra audit with durable per-invocation logs.
# It must never be called automatically by agents or build/test jobs.
[CmdletBinding(DefaultParameterSetName = 'Fresh')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'Resume')]
    [ValidatePattern('^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$')]
    [string]$ResumeSession
)

$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$artifactDirectory = Split-Path -Parent $repository
$promptPath = Join-Path $repository 'docs\zeus\ASTRA_SEARCH_PERF_RERUN_20261114.md'

if (-not (Test-Path -LiteralPath $promptPath -PathType Leaf)) {
    throw "Astra prompt not found: $promptPath"
}
if (-not (Get-Command codex -ErrorAction SilentlyContinue)) {
    throw 'Codex CLI is not on PATH.'
}

$utf8 = [System.Text.UTF8Encoding]::new($false)
$source = [System.IO.File]::ReadAllText($promptPath, [System.Text.Encoding]::UTF8)
$promptMatch = [regex]::Match($source, '(?s)<!-- ASTRA_PROMPT_BEGIN -->(.*?)<!-- ASTRA_PROMPT_END -->')
if (-not $promptMatch.Success) {
    throw "Astra prompt markers missing: $promptPath"
}
$prompt = $promptMatch.Groups[1].Value.Trim()
if ([string]::IsNullOrWhiteSpace($prompt)) { throw 'Astra prompt is empty.' }

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss-ffff'
$baseName = 'ASTRA_ZEUS_SEARCH_PERF_RERUN_' + $stamp
$jsonPath = Join-Path $artifactDirectory ($baseName + '.jsonl')
$reportPath = Join-Path $artifactDirectory ($baseName + '.md')
if ((Test-Path -LiteralPath $jsonPath) -or (Test-Path -LiteralPath $reportPath)) {
    throw "Existing Astra output would be overwritten: $baseName"
}

# ASCII-only CLI path arguments avoid the mojibake seen in the abandoned log.
$relativeReport = Join-Path '..' ($baseName + '.md')
$resumePrompt = 'Continue the Zeus search-performance audit from the saved session. Re-read docs/zeus/ASTRA_SEARCH_PERF_RERUN_20261114.md, especially the ASTRA_PROMPT section, and docs/zeus/SEARCH_PERFORMANCE_RECOVERY_20261114.md. Recheck current Git HEAD and source. Complete a Japanese source-cited report. Keep this a read-only investigation with no browsers, Goal, modifications or security-gate weakening. If quota is short, finish a supported partial report with concrete next steps.'

Write-Host ('Repository: ' + $repository)
Write-Host ('Progress JSONL: ' + $jsonPath)
Write-Host ('Final report (if completed): ' + $reportPath)
Write-Host ('Mode: ' + $(if ($PSCmdlet.ParameterSetName -eq 'Resume') { 'resume ' + $ResumeSession } else { 'new audit' }))

# Persist every event intact. Console stays bounded even for a lengthy Astra
# audit: a few source-cited progress messages, thread/session, quota and exit.
$script:displayedProgress = 0
$script:displayedErrors = 0
function Show-CodexEvent([string]$Line) {
    try { $event = $Line | ConvertFrom-Json -ErrorAction Stop }
    catch {
        if ($script:displayedErrors -lt 3 -and $Line -match '(?i)(usage limit|quota|rate.limit|^ERROR|failed)') {
            $script:displayedErrors++
            Write-Warning ($Line.Substring(0, [Math]::Min(900, $Line.Length)))
        }
        return
    }
    switch ($event.type) {
        'thread.started' {
            if ($event.thread_id) { Write-Host ('Codex thread: ' + $event.thread_id) }
        }
        'item.completed' {
            if ($event.item.type -eq 'agent_message' -and $script:displayedProgress -lt 3) {
                $script:displayedProgress++
                $message = [string]$event.item.text
                if ($message.Length -gt 1200) { $message = $message.Substring(0, 1200) + ' ... [full message in JSONL]' }
                Write-Host ('Astra progress ' + $script:displayedProgress + ': ' + $message)
            }
        }
        'error' {
            if ($script:displayedErrors -lt 3) {
                $script:displayedErrors++
                $message = [string]$event.message
                if ($message.Length -gt 900) { $message = $message.Substring(0, 900) + ' ... [full error in JSONL]' }
                Write-Warning ('Codex error: ' + $message)
            }
        }
        'turn.failed' {
            if ($script:displayedErrors -lt 3) {
                $script:displayedErrors++
                $message = [string]$event.error.message
                if ($message.Length -gt 900) { $message = $message.Substring(0, 900) + ' ... [full error in JSONL]' }
                Write-Warning ('Codex turn failed: ' + $message)
            }
        }
        'turn.completed' {
            Write-Host 'Codex turn completed. Inspect the saved final-answer file.'
        }
    }
}

$writer = [System.IO.StreamWriter]::new($jsonPath, $false, $utf8)
$exitCode = 1
Push-Location -LiteralPath $repository
try {
    # Windows PowerShell 5.1 pipes native input using $OutputEncoding.
    $OutputEncoding = $utf8
    [Console]::OutputEncoding = $utf8
    # PowerShell 5.1 treats native stderr as ErrorRecord in 2>&1; preserve it
    # instead of aborting before the session ID and quota error are persisted.
    $ErrorActionPreference = 'Continue'
    try {
        if ($PSCmdlet.ParameterSetName -eq 'Resume') {
            # -s, --json and -o belong to the parent `codex exec` command;
            # `codex exec resume --help` does not list these child options.
            & codex exec -m gpt-6-astra -c 'model_reasoning_effort=high' -s read-only --json -o $relativeReport resume $ResumeSession $resumePrompt 2>&1 | ForEach-Object {
                $line = [string]$_
                $writer.WriteLine($line)
                $writer.Flush()
                Show-CodexEvent -Line $line
            }
        } else {
            $prompt | & codex exec -m gpt-6-astra -c 'model_reasoning_effort=high' -s read-only --json -o $relativeReport - 2>&1 | ForEach-Object {
                $line = [string]$_
                $writer.WriteLine($line)
                $writer.Flush()
                Show-CodexEvent -Line $line
            }
        }
        $exitCode = $LASTEXITCODE
    } finally {
        $writer.Dispose()
    }
} finally {
    Pop-Location
}

$threadId = $null
foreach ($line in [System.IO.File]::ReadLines($jsonPath, [System.Text.Encoding]::UTF8)) {
    try { $event = $line | ConvertFrom-Json -ErrorAction Stop }
    catch { continue }
    if ($event.type -eq 'thread.started' -and $event.thread_id) {
        $threadId = [string]$event.thread_id
        break
    }
}
if (-not $threadId -and $ResumeSession) { $threadId = $ResumeSession }

Write-Host ('Codex exit code: ' + $exitCode)
Write-Host ('Saved JSONL: ' + $jsonPath)
if (Test-Path -LiteralPath $reportPath) {
    Write-Host ('Saved final-answer file (inspect for completion): ' + $reportPath)
} else {
    Write-Warning 'No final-answer file. The quota, network or other error may have interrupted the audit. Read the JSONL; do not treat it as a completed report.'
}
if ($threadId) {
    Write-Host ('Resume command: powershell.exe -NoProfile -ExecutionPolicy Bypass -File ''.\scripts\zeus\astra-search-performance.ps1'' -ResumeSession ''' + $threadId + '''')
} else {
    Write-Warning 'No Codex thread ID recorded in the JSONL. Inspect the log and session history before a manual retry.'
}
if ($exitCode -ne 0) {
    Write-Warning 'Astra did not exit successfully. Preserve this output and resume by the explicit session ID if available.'
}
exit $exitCode
