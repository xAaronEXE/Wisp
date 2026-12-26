//! Launcher registered with Microsoft Shell Launcher on supported editions.
//!
//! It performs no desktop work itself. It checks the consent and validation records, then
//! starts `wisp.exe --standalone-session` next to it with the launcher proof marker and waits.
//! If the shell cannot start or failed too often, it blocks startup and rolls back.
use smooth_core::standalone::{self as core, Consent, Validation};
use smooth_platform::{shellreg, util};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;

fn data() -> PathBuf {
    util::data_dir()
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
        eprintln!("wisp-standalone: refusing to start the shell:");
        for g in &gates {
            eprintln!("  - {}", g.text());
        }
        // Roll back on unsupported edition, Safe Mode, missing consent, or repeated failures.
        if gates.iter().any(|g| matches!(g, core::Gate::TooManyFailures | core::Gate::NotConsented | core::Gate::UnsupportedEdition | core::Gate::SafeMode)) {
            if shellreg::elevated() && smooth_core::mode::edition_supports_standalone(&edition) {
                let sid = shellreg::user_sid();
                if !sid.is_empty() {
                    let _ = shellreg::disable(&sid);
                }
            }
            let off = Consent { enabled: false, ..consent };
            let _ = core::save_json(&core::consent_path(&dir), &off);
            if !shellreg::explorer_running() {
                shellreg::start_explorer();
            }
            eprintln!("wisp-standalone: registration and consent were turned off; Explorer will be the shell.");
        }
        std::process::exit(3);
    }
    let child = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("wisp.exe"))).unwrap_or_else(|| PathBuf::from("wisp.exe"));
    let status = Command::new(&child).arg("--standalone-session").env("WISP_STANDALONE_SESSION", "1").creation_flags(CREATE_NEW_PROCESS_GROUP.0).status();
    match status {
        Ok(s) if s.success() => std::process::exit(0),
        Ok(s) => {
            eprintln!("wisp-standalone: shell exited with status {:?}", s.code());
            std::process::exit(s.code().unwrap_or(1));
        }
        Err(e) => {
            eprintln!("wisp-standalone: cannot start {}: {e}", child.display());
            std::process::exit(1);
        }
    }
}
