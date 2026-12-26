# Phase 4 validation harness for Wisp standalone mode.
# Run only in a disposable Windows 11 Enterprise / Education / IoT Enterprise VM as the test user.
# It never registers Shell Launcher itself. It checks the environment, guides the manual
# sign-in checks, and writes %LOCALAPPDATA%\WispDesktop\standalone-validation.json only if
# every check is confirmed.
$ErrorActionPreference = "Stop"

function Stop-Fail($msg) { Write-Host "FAIL: $msg" -ForegroundColor Red; exit 1 }

$edition = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion").EditionID
$supported = $edition -in @("Enterprise", "EnterpriseS", "Education", "IoTEnterprise", "IoTEnterpriseS")
if (-not $supported) { Stop-Fail "Edition $edition does not support Shell Launcher. Use a disposable Enterprise/Education VM." }
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) { Stop-Fail "Run this script from an elevated PowerShell in the disposable VM." }
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value

Write-Host "Wisp standalone VM check on $edition ($env:COMPUTERNAME), SID $sid"
Write-Host "Use a disposable VM snapshot. Wisp will not be registered by this script."
Write-Host "Deploy wisp.exe, wisp-standalone.exe and wisp-recover.exe from the package to a test folder, then run:"
Write-Host "  1. wisp.exe --import-from <old profile>        (optional)"
Write-Host "  2. wisp.exe --standalone-enable --yes         (in VM only)"
Write-Host "  3. Sign out and sign in again"

$checks = @(
    "Clean sign-in: Wisp desktop and bar appear, Start/search work, normal programs open and maximize",
    "Desktop items: folders/files/shortcuts show from the Desktop folder and open on double click",
    "Tray host and notifications: an app shows its tray icon and a Windows notification appears",
    "Lock/unlock and sleep/resume: desktop and bar come back; nothing is left hidden",
    "Multi-user: a second test user without consent gets the normal Windows desktop",
    "Crash recovery: kill wisp.exe three times; wisp-standalone refuses startup, disables Shell Launcher and starts Explorer",
    "Recovery: in Safe Mode or an elevated prompt, wisp-recover --restore removes Shell Launcher registration and restarts Explorer at next sign-in",
    "Servicing: Windows Update runs while Wisp is the shell and the VM still boots to a working desktop",
    "Rollback: wisp --standalone-disable or wisp-recover --reset-config returns to Explorer cleanly"
)
$confirmed = @()
foreach ($c in $checks) {
    $answer = Read-Host "Did this pass? [y/N] $c"
    if ($answer -notmatch '^(y|yes)$') { Stop-Fail "Check not confirmed: $c. No validation record was written." }
    $confirmed += $c
}
$dir = Join-Path $env:LOCALAPPDATA "WispDesktop"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$record = [ordered]@{
    passed = $true
    edition = $edition
    date = (Get-Date).ToString("yyyy-MM-dd")
    host = $env:COMPUTERNAME
    checks = $confirmed
}
$record | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 (Join-Path $dir "standalone-validation.json")
Write-Host "Validation record written to $dir\standalone-validation.json"
Write-Host "Keep the VM snapshot with this record. Restore the snapshot before repeating the tests."
