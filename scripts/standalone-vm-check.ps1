# Phase 4 validation harness for Wisp standalone mode.
# Run only in a disposable Windows 11 Enterprise / Education / IoT Enterprise VM as the test user,
# from an elevated PowerShell, in the folder that holds wisp.exe, wisp-standalone.exe and
# wisp-recover.exe (or pass -BinDir). It never edits Shell Launcher directly; it uses the
# guarded `wisp --standalone-enable` and `wisp --standalone-disable` commands.
#
# Enabling standalone needs a validation record, so a clean VM cannot be enabled first. The
# harness therefore writes a temporary validation record, enables Wisp, and asks you to confirm
# the nine manual checks. The temporary record is marked "temporary": true and holds no checks.
# Only when all checks pass is it replaced by the final record. If a check fails, or you stop
# the run, the temporary record is removed and standalone is turned off.
#
# Some checks need a sign-out, Safe Mode or a reboot. For those, answer s (later), do the test,
# then run this script again. It resumes from the saved progress. Use -Abort to stop a run and
# clean up without confirming the remaining checks.
param(
    [string]$BinDir = $PSScriptRoot,
    [switch]$Abort
)
$ErrorActionPreference = "Stop"

function Stop-Fail($msg) { Write-Host "FAIL: $msg" -ForegroundColor Red; exit 1 }

# Windows PowerShell 5.1 writes a byte order mark with Set-Content -Encoding UTF8. Wisp reads
# plain UTF-8 JSON, so write without a byte order mark.
function Write-Json($Path, $Data) {
    $text = $Data | ConvertTo-Json -Depth 4
    [System.IO.File]::WriteAllText($Path, $text, (New-Object System.Text.UTF8Encoding($false)))
}
function Read-Json($Path) {
    if (-not (Test-Path $Path)) { return $null }
    try { return (Get-Content -Raw -Path $Path | ConvertFrom-Json) } catch { return $null }
}

$edition = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion").EditionID
$supported = $edition -in @("Enterprise", "EnterpriseS", "Education", "IoTEnterprise", "IoTEnterpriseS")
if (-not $supported) { Stop-Fail "Edition $edition does not support Shell Launcher. Use a disposable Enterprise/Education VM." }
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) { Stop-Fail "Run this script from an elevated PowerShell in the disposable VM." }

$wisp = Join-Path $BinDir "wisp.exe"
$wrapper = Join-Path $BinDir "wisp-standalone.exe"
$recover = Join-Path $BinDir "wisp-recover.exe"
foreach ($f in @($wisp, $wrapper, $recover)) {
    if (-not (Test-Path $f)) { Stop-Fail "Missing $f. Copy wisp.exe, wisp-standalone.exe and wisp-recover.exe next to the script, or pass -BinDir." }
}

$dataDir = if ($env:WISP_HOME) { $env:WISP_HOME } else { Join-Path $env:LOCALAPPDATA "WispDesktop" }
$recordPath = Join-Path $dataDir "standalone-validation.json"
$backupPath = Join-Path $dataDir "standalone-validation.json.before-vm-check"
$progressPath = Join-Path $dataDir "standalone-vm-progress.json"
if (-not (Test-Path $dataDir)) { New-Item -ItemType Directory -Force -Path $dataDir | Out-Null }

$script:Progress = Read-Json $progressPath
$record = Read-Json $recordPath

# Stop a validation run: turn standalone off, remove only a temporary record, restore any
# record that was present before the run, and clear the progress. A final record is never
# removed here.
function Stop-Validation($Reason) {
    Write-Host "FAIL: $Reason" -ForegroundColor Red
    $current = Read-Json $recordPath
    $temporary = ($current -and $current.temporary -eq $true)
    if (($script:Progress -and $script:Progress.enabled) -or $temporary) {
        Write-Host "Turning standalone off..."
        & $wisp --standalone-disable
        if ($LASTEXITCODE -ne 0) {
            Write-Host "wisp --standalone-disable failed (exit $LASTEXITCODE). Trying wisp-recover --restore." -ForegroundColor Yellow
            & $recover --restore
        }
    }
    if ($temporary) {
        Remove-Item -Force $recordPath
        if (Test-Path $backupPath) { Move-Item -Force $backupPath $recordPath }
    }
    if (Test-Path $progressPath) { Remove-Item -Force $progressPath }
    Write-Host "No validation record was kept. Restore the VM snapshot before you try again." -ForegroundColor Yellow
    exit 1
}

$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
Write-Host "Wisp standalone VM check on $edition ($env:COMPUTERNAME), SID $sid"
Write-Host "Use a disposable VM snapshot. Data folder: $dataDir"

if ($Abort) {
    if (-not $script:Progress -and -not ($record -and $record.temporary -eq $true)) {
        Write-Host "No validation run is in progress; nothing to abort."
        exit 0
    }
    Stop-Validation "Validation run aborted."
}

if ($script:Progress -and ($script:Progress.edition -ne $edition)) {
    Stop-Validation "A validation run from edition $($script:Progress.edition) was left open."
}

if (-not $script:Progress) {
    # Start a new run: keep any earlier record aside, then write the temporary record that
    # lets the guarded enable command pass its validation gate for this test only.
    if ($record -and $record.temporary -ne $true) {
        Copy-Item -Force $recordPath $backupPath
    } elseif (Test-Path $backupPath) {
        Remove-Item -Force $backupPath
    }
    $script:Progress = [ordered]@{
        edition = $edition
        date = (Get-Date).ToString("yyyy-MM-dd")
        host = $env:COMPUTERNAME
        enabled = $false
        confirmed = @()
    }
    $temporary = [ordered]@{
        passed = $true
        edition = $edition
        date = $script:Progress.date
        host = $env:COMPUTERNAME
        checks = @()
        temporary = $true
    }
    Write-Json $recordPath $temporary
    Write-Json $progressPath $script:Progress
    Write-Host "Wrote a temporary validation record for this test run. No checks are recorded yet."
} else {
    # Resume: make sure the temporary record is still in place.
    if (-not $record -or $record.temporary -ne $true) {
        $temporary = [ordered]@{
            passed = $true
            edition = $edition
            date = $script:Progress.date
            host = $script:Progress.host
            checks = @()
            temporary = $true
        }
        Write-Json $recordPath $temporary
    }
}

if (-not $script:Progress.enabled) {
    Write-Host "Enabling standalone for this validation run..."
    & $wisp --standalone-enable --yes
    if ($LASTEXITCODE -ne 0) { Stop-Validation "wisp --standalone-enable failed with exit code $LASTEXITCODE." }
    $script:Progress.enabled = $true
    Write-Json $progressPath $script:Progress
    Write-Host "Standalone is registered for this user. Sign out and sign in again so Wisp starts as the shell."
    Write-Host "Then run this script again to continue the checks. Use -Abort to stop and return to Explorer."
    exit 0
}

$checks = @(
    "Clean sign-in: Wisp desktop and bar appear, Start/search work, normal programs open and maximize",
    "Desktop items: folders/files/shortcuts show from the Desktop folder and open on double click",
    "Tray host and notifications: an app shows its tray icon and a Windows notification appears",
    "Lock/unlock and sleep/resume: desktop and bar come back; nothing is left hidden",
    "Multi-user: a second test user without consent gets the normal Windows desktop",
    "Crash recovery: kill wisp.exe three times; wisp-standalone refuses startup, turns consent off and starts Explorer (Shell Launcher removal needs elevated wisp-recover --restore if the wrapper is not elevated)",
    "Recovery: in Safe Mode or an elevated prompt, wisp-recover --restore removes Shell Launcher registration and restarts Explorer at next sign-in",
    "Servicing: Windows Update runs while Wisp is the shell and the VM still boots to a working desktop",
    "Rollback: wisp --standalone-disable or wisp-recover --reset-config returns to Explorer cleanly"
)
$confirmed = New-Object System.Collections.Generic.List[string]
foreach ($c in @($script:Progress.confirmed)) {
    if ($c -is [string] -and $c.Length -gt 0) { $confirmed.Add($c) }
}

Write-Host "Answer y = passed, n = failed, s = later. Some checks need a sign-out, Safe Mode or a reboot:"
Write-Host "answer s for those, do the test, then run this script again to continue."
foreach ($c in $checks) {
    if ($confirmed.Contains($c)) {
        Write-Host "Already confirmed: $c" -ForegroundColor DarkGray
        continue
    }
    Write-Host ""
    $answer = Read-Host "Passed? [y=pass, n=fail, s=later] $c"
    if ($answer -match '^(y|yes)$') {
        $confirmed.Add($c)
        $script:Progress.confirmed = @($confirmed)
        Write-Json $progressPath $script:Progress
    } elseif ($answer -match '^(s|l|later)$') {
        Write-Host "Saved for later. Do the test, then run this script again."
    } else {
        Stop-Validation "Check not confirmed: $c"
    }
}

$left = @($checks | Where-Object { -not $confirmed.Contains($_) })
if ($left.Count -gt 0) {
    Write-Host ""
    Write-Host "Not finished. $($left.Count) check(s) still open:"
    foreach ($c in $left) { Write-Host "  - $c" }
    Write-Host "The temporary record stays until every check passes. Run this script again later, or use -Abort."
    exit 0
}

$final = [ordered]@{
    passed = $true
    edition = $edition
    date = $script:Progress.date
    host = $script:Progress.host
    checks = @($checks)
}
Write-Json $recordPath $final
Remove-Item -Force $progressPath
if (Test-Path $backupPath) { Remove-Item -Force $backupPath }
Write-Host "All $($checks.Count) checks confirmed. Final validation record written to $recordPath"
Write-Host "Standalone stays enabled until you disable it or restore the VM snapshot."
Write-Host "Keep the VM snapshot with this record. Restore the snapshot before repeating the tests."
