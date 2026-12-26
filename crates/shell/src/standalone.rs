//! Standalone mode control: CLI commands, safeguarded enable/disable and session checks.
use smooth_core::recovery;
use smooth_core::standalone::{self as core, Consent, Gate, Validation};
use smooth_platform::{shellreg, util};
use std::path::PathBuf;

pub fn shell_exe() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join(r"Programs\WispDesktop\wisp-standalone.exe")
}

fn print_gates(gates: &[Gate]) {
    for g in gates {
        eprintln!("  - {}", g.text());
    }
}

fn print_registration() {
    match shellreg::status() {
        shellreg::Status::Enabled => println!("Shell Launcher registration for this user: enabled"),
        shellreg::Status::Disabled => println!("Shell Launcher registration for this user: disabled"),
        shellreg::Status::Unsupported => println!("Shell Launcher registration: not available on this edition"),
        shellreg::Status::Unknown(e) => println!("Shell Launcher registration: unknown ({e})"),
    }
}

/// `--standalone-status`: explain every safeguard without changing anything.
pub fn status() -> i32 {
    let edition = util::edition_id();
    let dir = util::data_dir();
    let consent: Consent = core::load_consent(&dir);
    let validation: Validation = core::load_validation(&dir);
    let safe = shellreg::safe_boot();
    println!("Wisp standalone shell status");
    println!("Windows edition: {} (Shell Launcher supported: {})", if edition.is_empty() { "unknown" } else { &edition }, smooth_core::mode::edition_supports_standalone(&edition));
    println!(
        "Consent: {} (edition {}, shell {})",
        if consent.enabled { "enabled" } else { "off" },
        if consent.edition.is_empty() { "none" } else { &consent.edition },
        if consent.shell_exe.is_empty() { "none" } else { &consent.shell_exe }
    );
    println!(
        "VM validation: {} (edition {}, date {}, host {})",
        if validation.passed { "passed" } else { "not passed" },
        if validation.edition.is_empty() { "none" } else { &validation.edition },
        if validation.date.is_empty() { "none" } else { &validation.date },
        if validation.host.is_empty() { "none" } else { &validation.host }
    );
    println!("Safe Mode: {} · elevated: {}", if safe { "yes" } else { "no" }, if shellreg::elevated() { "yes" } else { "no" });
    print_registration();
    let g = core::registration_gates(&edition, &validation, safe, shellreg::elevated());
    if g.is_empty() {
        println!("Registration gates: ready (with --yes)");
    } else {
        println!("Registration gates: blocked");
        print_gates(&g);
    }
    0
}

/// Check only: `--standalone`. Keeps the earlier contract: exit code 3 when blocked.
pub fn check() -> i32 {
    let edition = util::edition_id();
    if let Some(why) = smooth_core::mode::standalone_block_reason(&edition) {
        eprintln!("Standalone mode refused: {why} (edition: {}).", if edition.is_empty() { "unknown" } else { &edition });
        return 3;
    }
    let dir = util::data_dir();
    let validation: Validation = core::load_validation(&dir);
    let consent: Consent = core::load_consent(&dir);
    let gates = core::registration_gates(&edition, &validation, shellreg::safe_boot(), shellreg::elevated());
    let registered = Some(matches!(shellreg::status(), shellreg::Status::Enabled));
    let mut all = gates;
    for g in core::session_gates(&edition, &consent, &validation, shellreg::safe_boot(), true, registered, 0) {
        if !all.contains(&g) {
            all.push(g);
        }
    }
    if all.is_empty() {
        println!("Standalone mode is enabled and can start after sign-out. Use --standalone-disable to return to Explorer.");
        0
    } else {
        eprintln!("Standalone mode is not ready on this PC:");
        print_gates(&all);
        3
    }
}

/// `--standalone-enable --yes`: explicit, gated registration through Shell Launcher.
pub fn enable(confirmed: bool) -> i32 {
    let edition = util::edition_id();
    let dir = util::data_dir();
    let validation: Validation = core::load_validation(&dir);
    let gates = core::registration_gates(&edition, &validation, shellreg::safe_boot(), shellreg::elevated());
    if let Some(why) = smooth_core::mode::standalone_block_reason(&edition) {
        eprintln!("Standalone mode refused: {why} (edition: {}).", if edition.is_empty() { "unknown" } else { &edition });
        return 3;
    }
    if !gates.is_empty() {
        eprintln!("Standalone enable blocked:");
        print_gates(&gates);
        return 3;
    }
    if !confirmed {
        eprintln!("Standalone enable needs explicit confirmation: run `wisp --standalone-enable --yes`.");
        eprintln!("This registers Microsoft Shell Launcher for your user through WESL_UserSetting and starts Wisp after sign-in.");
        return 2;
    }
    let exe = shell_exe();
    if let Err(e) = install_binaries(&exe) {
        eprintln!("Could not place the standalone launcher: {e}");
        return 1;
    }
    let sid = shellreg::user_sid();
    if sid.is_empty() {
        eprintln!("Could not read the current user SID. Nothing was changed.");
        return 1;
    }
    let consent = Consent { enabled: true, edition: edition.clone(), shell_exe: exe.to_string_lossy().into_owned(), enabled_at: util::now() };
    if let Err(e) = core::save_json(&core::consent_path(&dir), &consent) {
        eprintln!("Could not write consent: {e}");
        return 1;
    }
    if let Err(e) = shellreg::enable(&sid, &consent.shell_exe) {
        // Clean up a partial registration (for example SetShell succeeded and SetEnabled failed).
        let _ = shellreg::disable(&sid);
        let off = Consent { enabled: false, ..consent };
        let _ = core::save_json(&core::consent_path(&dir), &off);
        eprintln!("Shell Launcher registration failed: {e}");
        eprintln!("Consent was reverted to off and a partial registration was removed.");
        return 1;
    }
    println!("Standalone shell registered for this user via Shell Launcher.");
    println!("Shell: {}", consent.shell_exe);
    println!("Sign out and sign in again to start Wisp as the shell.");
    println!("To go back: `wisp --standalone-disable`, or `wisp-recover --restore` from an elevated prompt or Safe Mode.");
    0
}

fn install_binaries(target: &PathBuf) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = target.parent().ok_or("bad target path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let wrapper = dir.join("wisp-standalone.exe");
    let src_wrapper = me.with_file_name("wisp-standalone.exe");
    if !src_wrapper.exists() {
        return Err(format!("{} is missing; build or unpack the full Wisp package first", src_wrapper.display()));
    }
    if me != *target {
        std::fs::copy(&me, target).map_err(|e| e.to_string())?;
    }
    if src_wrapper != wrapper {
        std::fs::copy(&src_wrapper, &wrapper).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `--standalone-disable`: remove the Shell Launcher assignment and clear consent.
pub fn disable() -> i32 {
    let edition = util::edition_id();
    let dir = util::data_dir();
    let sid = shellreg::user_sid();
    let mut state_known = true;
    if smooth_core::mode::edition_supports_standalone(&edition) {
        match shellreg::status() {
            shellreg::Status::Enabled => {
                if !shellreg::elevated() {
                    eprintln!("Shell Launcher is enabled for this user. Run `wisp --standalone-disable` from an elevated prompt, or use `wisp-recover --restore`.");
                    return 1;
                }
                if let Err(e) = shellreg::disable(&sid) {
                    eprintln!("Could not disable Shell Launcher: {e}");
                    return 1;
                }
                println!("Shell Launcher was disabled and the Wisp shell assignment was removed.");
            }
            shellreg::Status::Disabled => println!("Shell Launcher is already disabled."),
            shellreg::Status::Unsupported => println!("Shell Launcher is not available on this edition; nothing to remove."),
            shellreg::Status::Unknown(e) => {
                eprintln!("Could not check Shell Launcher state: {e}");
                eprintln!("Consent is turned off below, but check that Shell Launcher is removed with `wisp --standalone-status` or `wisp-recover --restore`.");
                state_known = false;
            }
        }
    }
    let consent = Consent { enabled: false, ..core::load_consent(&dir) };
    let _ = core::save_json(&core::consent_path(&dir), &consent);
    if std::env::var_os("WISP_TEST").is_none() && !shellreg::explorer_running() {
        shellreg::start_explorer();
    }
    if state_known {
        println!("Standalone consent is off. Explorer will be the shell at the next sign-in.");
        0
    } else {
        1
    }
}

/// Checks inside `wisp.exe --standalone-session`, started by wisp-standalone.exe.
pub fn session_allowed() -> Result<(), String> {
    let edition = util::edition_id();
    let dir = util::data_dir();
    let consent: Consent = core::load_consent(&dir);
    let validation: Validation = core::load_validation(&dir);
    let launched = std::env::var_os("WISP_STANDALONE_SESSION").is_some();
    let registered = if std::env::var_os("WISP_TEST").is_some() { None } else { Some(matches!(shellreg::status(), shellreg::Status::Enabled)) };
    let unclean = recovery::load(&dir).map(|r| if r.ready { 0 } else { r.attempts }).unwrap_or(0);
    let gates = core::session_gates(&edition, &consent, &validation, shellreg::safe_boot(), launched, if std::env::var_os("WISP_TEST").is_some() { Some(true) } else { registered }, unclean);
    if gates.is_empty() {
        Ok(())
    } else {
        Err(gates.iter().map(|g| format!("- {}", g.text())).collect::<Vec<_>>().join("\n"))
    }
}
