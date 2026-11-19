# Zeus large-work entrypoint. A StackMarshal infrastructure failure must not
# prevent the caller from continuing the *actual* work via direct MCP.
# This script never edits source, Git branches, user profiles or release keys.
param(
    [Parameter(Mandatory = $true)]
    [ValidateNotNullOrEmpty()]
    [string]$Objective,
    [ValidateSet('build', 'quick-explore', 'release-audit')]
    [string]$Workflow = 'build',
    [ValidateSet('quick', 'standard', 'deep')]
    [string]$Budget = 'standard',
    [switch]$ProbeOnly
)

$ErrorActionPreference = 'Stop'
$repo = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))

function Write-Result([bool]$started, [bool]$verified, [string]$id, [string]$reason) {
    [pscustomobject]@{
        run_started = $started
        run_verified = $verified
        run_id = $id
        fallback_to_direct_mcp = -not $verified
        reason = $reason
    } | ConvertTo-Json -Compress
}

if ($Objective.Trim().Length -gt 512) {
    Write-Result $false $false '' 'objective_too_long'
    return
}
if ($Objective -match '[\r\n&|<>^%!"`]') {
    # On Windows the StackMarshal launcher is a .cmd shim. Reject characters
    # with cmd.exe expansion/redirection meaning rather than assume that
    # PowerShell's argument passing will quote them safely through the shim.
    Write-Result $false $false '' 'unsafe_objective_shell_characters'
    return
}

$command = Get-Command stackmarshal -ErrorAction SilentlyContinue
if ($null -eq $command) {
    Write-Result $false $false '' 'stackmarshal_not_installed'
    return
}

Push-Location -LiteralPath $repo
try {
    # An installed CLI is not the same as a healthy orchestrator.
    $doctorText = & $command.Source doctor | Out-String
    if ($LASTEXITCODE -ne 0) {
        Write-Result $false $false '' 'doctor_failed'
        return
    }
    $doctor = $doctorText | ConvertFrom-Json
    if ($doctor.ready -ne $true -or $doctor.core_ready -ne $true) {
        Write-Result $false $false '' 'doctor_not_ready'
        return
    }
    if ($ProbeOnly) {
        Write-Result $false $false '' 'probe_ready_no_run_started'
        return
    }

    # StackMarshal 1.2 requires explicit named-tool intent in --invocation;
    # a bare goal is refused with explicit_invocation_required. The owner has
    # authorized automatic Run creation for large work in AGENTS.md, so name
    # that authorized mechanism explicitly rather than silently falling back.
    $invocation = "Use StackMarshal to manage $Objective"
    $resultText = & $command.Source start --mode build --workflow $Workflow --budget $Budget --invocation $invocation | Out-String
    if ($LASTEXITCODE -ne 0) {
        Write-Result $false $false '' 'start_failed_or_unconfirmed'
        return
    }
    $created = $resultText | ConvertFrom-Json
    $id = [string]$created.run_id
    if ([string]::IsNullOrWhiteSpace($id) -and $null -ne $created.state) {
        $id = [string]$created.state.run_id
    }
    if ($id -notmatch '^[0-9]{8}-[0-9]{6}-[0-9a-f]{8}$') {
        # Don't start a second Run automatically: the first may exist.
        Write-Result $true $false '' 'start_result_unverified_check_state_before_retry'
        return
    }
    $stateText = & $command.Source state show --run-id $id | Out-String
    if ($LASTEXITCODE -ne 0) {
        Write-Result $true $false $id 'state_verification_failed'
        return
    }
    $record = $stateText | ConvertFrom-Json
    if ($record.state.run_id -ne $id -or $record.state.status -ne 'RUNNING') {
        Write-Result $true $false $id 'state_mismatch'
        return
    }
    Write-Result $true $true $id 'run_ready'
} catch {
    # No private exception/path text is logged. A Run may already exist if
    # failure happened *after* the start call; do not blindly retry it.
    Write-Result $false $false '' 'stackmarshal_exception_check_state_before_retry'
} finally {
    Pop-Location
}
