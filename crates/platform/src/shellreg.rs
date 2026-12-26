//! Windows Shell Launcher registration and identity helpers.
//!
//! Registration uses Microsoft's documented `WESL_UserSetting` WMI class in
//! `root\standardcimv2\embedded`. It exists only on Enterprise, Education and IoT Enterprise.
//! Callers must check the edition, Safe Mode, elevation, consent and VM validation first.
use crate::util;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOWNORMAL};

/// Exact Windows user SID of this process, e.g. `S-1-5-21-...`.
pub fn user_sid() -> String {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return String::new();
        }
        let token = t;
        let mut n = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut n);
        let mut buf = vec![0u8; n as usize];
        let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as _), n, &mut n).is_ok();
        let _ = CloseHandle(token);
        if !ok {
            return String::new();
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut p = PWSTR::null();
        if ConvertSidToStringSidW(tu.User.Sid, &mut p).is_ok() {
            let s = p.to_string().unwrap_or_default();
            LocalFree(Some(HLOCAL(p.0 as _)));
            s
        } else {
            String::new()
        }
    }
}

/// Windows was started into Safe Mode.
pub fn safe_boot() -> bool {
    util::reg_text(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control", "SystemStartOptions").unwrap_or_default().to_ascii_uppercase().contains("SAFEBOOT")
}

/// This process has an elevated token.
pub fn elevated() -> bool {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0u32;
        let ok = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        ok && e.TokenIsElevated != 0
    }
}

/// Explorer's taskbar window exists.
pub fn explorer_running() -> bool {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).is_ok() }
}

/// Start Explorer for the current user after shell registration is removed.
pub fn start_explorer() {
    unsafe {
        ShellExecuteW(None, w!("open"), w!("explorer.exe"), None, None, SW_SHOWNORMAL);
    }
}

fn quote(s: &str) -> String {
    s.replace('\'', "''")
}

fn powershell(script: &str) -> std::result::Result<String, String> {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .map_err(|e| format!("cannot start PowerShell: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let fallback = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if err.is_empty() { fallback } else { err });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The PowerShell that asks Windows whether Shell Launcher is enabled.
pub fn status_script() -> &'static str {
    r#"$ErrorActionPreference='Stop'
try {
  $w=[wmiclass]'root\standardcimv2\embedded:WESL_UserSetting'
  $on=$w.GetEnabled().Enabled
  if ($null -eq $on) { 'enabled=unknown' } elseif ($on) { 'enabled=true' } else { 'enabled=false' }
} catch { 'enabled=unsupported' }"#
}

/// PowerShell that assigns the shell for one SID and turns Shell Launcher on.
/// DefaultAction 0 = restart the shell when it exits.
pub fn enable_script(sid: &str, exe: &str) -> String {
    format!(
        r#"$ErrorActionPreference='Stop'
$w=[wmiclass]'root\standardcimv2\embedded:WESL_UserSetting'
if ($null -eq $w) {{ throw 'WESL_UserSetting is not available' }}
$r=$w.SetShell('{}','{}',0)
if ($r.ReturnValue -ne 0) {{ throw "SetShell failed: $($r.ReturnValue)" }}
$r=$w.SetEnabled($true)
if ($r.ReturnValue -ne 0) {{ throw "SetEnabled failed: $($r.ReturnValue)" }}
'enabled=true'"#,
        quote(sid),
        quote(exe)
    )
}

/// PowerShell that removes the assignment for one SID and turns Shell Launcher off.
/// Safe to run repeatedly and safe in Safe Mode. Reports `disabled` only when Windows
/// confirms that Shell Launcher is off; `unavailable` when the class does not exist.
pub fn disable_script(sid: &str) -> String {
    format!(
        r#"$ErrorActionPreference='Stop'
try {{ $w=[wmiclass]'root\standardcimv2\embedded:WESL_UserSetting' }} catch {{ 'unavailable'; exit 0 }}
if ($null -eq $w) {{ 'unavailable'; exit 0 }}
try {{ $r=$w.SetShell('{}','',0) }} catch {{}}
try {{ $r=$w.RemoveCustomShell('{}') }} catch {{}}
try {{ $r=$w.SetEnabled($false) }} catch {{}}
$on=$w.GetEnabled().Enabled
if ($on) {{ throw 'Shell Launcher is still enabled' }}
'disabled'"#,
        quote(sid),
        quote(sid)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Enabled,
    Disabled,
    Unsupported,
    Unknown(String),
}

pub fn parse_status(out: &str) -> Status {
    match out.trim().lines().last().unwrap_or("").trim() {
        "enabled=true" => Status::Enabled,
        "enabled=false" => Status::Disabled,
        "enabled=unsupported" => Status::Unsupported,
        other => Status::Unknown(other.to_string()),
    }
}

pub fn status() -> Status {
    match powershell(status_script()) {
        Ok(out) => parse_status(&out),
        Err(e) => Status::Unknown(e),
    }
}

pub fn enable(sid: &str, exe: &str) -> std::result::Result<(), String> {
    powershell(&enable_script(sid, exe)).map(|_| ())
}
pub fn disable(sid: &str) -> std::result::Result<(), String> {
    powershell(&disable_script(sid)).map(|_| ())
}

/// Recovery path: turn Shell Launcher off for this user if this edition could have it.
/// Returns a human-readable result. Never touches the registry directly.
pub fn disable_for_recovery() -> String {
    let edition = util::edition_id();
    if !smooth_core::mode::edition_supports_standalone(&edition) {
        return "Shell Launcher is not supported on this Windows edition; nothing to remove.".into();
    }
    let sid = user_sid();
    if sid.is_empty() {
        return "Could not read the current user SID; Shell Launcher was not changed.".into();
    }
    if !elevated() {
        return "Administrator rights are needed to remove the Shell Launcher registration; run --restore from an elevated prompt or Safe Mode.".into();
    }
    match status() {
        Status::Disabled => "Shell Launcher is already disabled.".into(),
        Status::Unsupported => "This Windows edition does not provide WESL_UserSetting; Shell Launcher is not registered.".into(),
        Status::Unknown(e) => format!("Could not read Shell Launcher state: {e}"),
        Status::Enabled => match disable(&sid) {
            Ok(()) => "Shell Launcher was disabled and the Wisp shell assignment was removed.".into(),
            Err(e) => format!("Could not disable Shell Launcher: {e}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_quote_user_input_and_use_documented_class() {
        let s = enable_script("S-1-5-21-1", r"C:\Users\O'Brien\wisp-standalone.exe");
        assert!(s.contains(r"root\standardcimv2\embedded:WESL_UserSetting"));
        assert!(s.contains(r"SetShell('S-1-5-21-1','C:\Users\O''Brien\wisp-standalone.exe',0)"));
        assert!(s.contains("SetEnabled($true)"));
        let d = disable_script("S-1-5-21-1");
        assert!(d.contains("SetEnabled($false)"));
        assert!(d.contains("RemoveCustomShell('S-1-5-21-1')"));
        assert!(d.contains("if ($on) { throw 'Shell Launcher is still enabled' }"));
        assert!(status_script().contains("GetEnabled"));
    }

    #[test]
    fn parses_status_lines() {
        assert_eq!(parse_status("noise\nenabled=true\n"), Status::Enabled);
        assert_eq!(parse_status("enabled=false"), Status::Disabled);
        assert_eq!(parse_status("enabled=unsupported"), Status::Unsupported);
        assert_eq!(parse_status("weird"), Status::Unknown("weird".into()));
    }

    #[test]
    fn sid_looks_like_a_windows_sid() {
        let sid = user_sid();
        // On a real Windows account this is always S-1-...; allow empty only in odd service contexts.
        assert!(sid.is_empty() || (sid.starts_with("S-1-") && sid.len() > 6), "unexpected SID: {sid}");
        assert!(!safe_boot(), "tests should not run in Safe Mode");
    }
}
