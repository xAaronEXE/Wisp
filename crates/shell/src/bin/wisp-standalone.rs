#![windows_subsystem = "windows"]
//! Launcher registered with Microsoft Shell Launcher on supported editions.
//!
//! It performs no desktop work itself. It checks the consent and validation records, then
//! starts `wisp.exe --standalone-session` next to it with the launcher proof marker and waits.
//! If the shell cannot start or failed too often, it blocks startup, turns consent off and
//! starts Explorer. Removing Shell Launcher registration needs an elevated process; the
//! launcher tries that only when it already has administrator rights.
use smooth_core::standalone::{self as core, Consent, Validation};
use smooth_platform::{shellreg, util};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

fn data() -> PathBuf {
    util::data_dir()
}

/// Launcher output is invisible when Shell Launcher starts it, so keep the last error in the
/// data folder next to the desktop layer's error file.
fn note(text: &str) {
    let _ = std::fs::create_dir_all(data());
    let _ = std::fs::write(data().join("standalone-error.txt"), format!("{}\n", text.trim_end()));
}

fn rollback(consent: &Consent, reason: &str) {
    let dir = data();
    let mut removed = false;
    if shellreg::elevated() && smooth_core::mode::edition_supports_standalone(&util::edition_id()) {
        let sid = shellreg::user_sid();
        if !sid.is_empty() {
            removed = shellreg::disable(&sid).is_ok();
        }
    }
    let off = Consent { enabled: false, ..consent.clone() };
    let _ = core::save_json(&core::consent_path(&dir), &off);
    if !shellreg::explorer_running() {
        shellreg::start_explorer();
    }
    let msg = if removed {
        format!("{reason}\nShell Launcher registration and consent were turned off; Explorer will be the shell.")
    } else {
        format!("{reason}\nConsent was turned off and Explorer was started. Shell Launcher registration was not removed (administrator rights are needed); run `wisp-recover --restore` from an elevated prompt.")
    };
    eprintln!("wisp-standalone: {msg}");
    note(&msg);
}

fn main() {
    let edition = util::edition_id();
    let dir = data();
    let consent: Consent = core::load_consent(&dir);
    let validation: Validation = core::load_validation(&dir);
    let unclean = smooth_core::recovery::load(&dir).map(|r| if r.ready { 0 } else { r.attempts + 1 }).unwrap_or(0);
    let registered = if std::env::var_os("WISP_TEST").is_some() { Some(true) } else { Some(matches!(shellreg::status(), shellreg::Status::Enabled)) };
    let gates = core::session_gates(&edition, &consent, &validation, shellreg::safe_boot(), true, registered, unclean);
    if !gates.is_empty() {
        let reasons: Vec<String> = gates.iter().map(|g| format!("- {}", g.text())).collect();
        let joined = reasons.join("\n");
        eprintln!("wisp-standalone: refusing to start the shell:\n{joined}");
        // Roll back on unsupported edition, Safe Mode, missing consent, or repeated failures.
        // A failed registration query is not a rollback reason by itself; the retry limit
        // covers repeated failures.
        if gates.iter().any(|g| matches!(g, core::Gate::TooManyFailures | core::Gate::NotConsented | core::Gate::UnsupportedEdition | core::Gate::SafeMode)) {
            rollback(&consent, &format!("wisp-standalone: refusing to start the shell:\n{joined}"));
        } else {
            note(&format!("wisp-standalone: refusing to start the shell:\n{joined}"));
        }
        std::process::exit(3);
    }
    let child = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("wisp.exe"))).unwrap_or_else(|| PathBuf::from("wisp.exe"));
    let status = Command::new(&child).arg("--standalone-session").env("WISP_STANDALONE_SESSION", "1").creation_flags(CREATE_NEW_PROCESS_GROUP.0).status();
    match status {
        Ok(s) if s.success() => std::process::exit(0),
        Ok(s) => {
            let msg = format!("wisp-standalone: shell exited with status {:?}", s.code());
            eprintln!("{msg}");
            note(&msg);
            std::process::exit(s.code().unwrap_or(1));
        }
        Err(e) => {
            let msg = format!("wisp-standalone: cannot start {}: {e}", child.display());
            eprintln!("{msg}");
            note(&msg);
            std::process::exit(1);
        }
    }
}
