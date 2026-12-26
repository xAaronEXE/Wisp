//! Minimal, keyboard-accessible recovery utility for Wisp.
//!
//! It works without the bar, the compositor, the network or a valid profile.
//! Start it from Task Manager (File > Run new task) or a terminal:
//!   wisp-recover --status
//!   wisp-recover --restore        (idempotent; restores the taskbar and clears startup)
//!   wisp-recover --reset-config   (keeps the damaged config as a .damaged copy)
//!   wisp-recover --diagnose
//!   wisp-recover --capabilities
use smooth_core::standalone as core_standalone;
use smooth_core::{mode, recovery};
use smooth_platform::{shellreg, taskbar, util};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const HELP: &str = "wisp-recover [option]
  --status        show profile, edition and recovery state
  --restore       bring the Windows taskbar back, stop Wisp starting with Windows and remove Shell Launcher registration
  --reset-config  move a damaged config.toml aside, restore the last backup and turn standalone off
  --diagnose      print sanitized diagnostic information
  --capabilities  show the operating-mode capability table
  --help";

fn data() -> PathBuf {
    util::data_dir()
}
fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--status") | None => status(),
        Some("--restore") => restore(),
        Some("--reset-config") => reset_config(),
        Some("--diagnose") => diagnose(),
        Some("--capabilities") => capabilities(),
        Some("--help") | Some("-h") | Some("/?") => {
            println!("{HELP}");
            0
        }
        Some(other) => {
            eprintln!("unknown option: {other}\n{HELP}");
            2
        }
    };
    std::process::exit(code);
}

fn owner_ok(r: &recovery::Record) -> bool {
    r.owner.eq_ignore_ascii_case(&util::user_name()) && r.session == util::session_id()
}

fn status() -> i32 {
    let dir = data();
    let edition = util::edition_id();
    println!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION"));
    println!("Data folder: {}", dir.display());
    println!("Windows edition: {} (standalone supported: {})", if edition.is_empty() { "unknown" } else { &edition }, mode::edition_supports_standalone(&edition));
    if let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        match smooth_core::profile::legacy_profile(&base) {
            Some(p) => println!("Legacy 0.5.0 profile detected at {} (left untouched; import with wisp --import-from <dir>)", p.display()),
            None => println!("Legacy 0.5.0 profile: none"),
        }
    }
    println!("Config file: {}", if dir.join("config.toml").exists() { "present" } else { "absent (defaults)" });
    match recovery::load(&dir) {
        Ok(r) => {
            let check = recovery::validate(&r, smooth_core::APP, &util::user_name(), &shellreg::user_sid(), util::session_id());
            println!(
                "Recovery record: version {} mode {} ready {} attempts {} (validation: {})",
                r.version,
                r.mode,
                r.ready,
                r.attempts,
                match check {
                    Ok(()) => "ok",
                    Err(e) => e,
                }
            );
            if check.is_ok() && !r.ready {
                println!("The last run did not finish cleanly. Run --restore, or start Wisp again.");
            }
        }
        Err(_) => println!("Recovery record: none"),
    }
    let dir = data();
    let consent = core_standalone::load_consent(&dir);
    let validation = core_standalone::load_validation(&dir);
    println!("Standalone consent: {} · VM validation: {}", if consent.enabled { "enabled" } else { "off" }, if validation.passed { "passed" } else { "not passed" });
    println!("Taskbar note: {}", if taskbar::hidden() { "present (restore pending)" } else { "absent" });
    0
}

/// Idempotent: repeated calls have the same effect and succeed.
fn restore() -> i32 {
    taskbar::restore();
    if let Ok(r) = recovery::load(&data()) {
        for action in recovery::rollback_plan(&r, owner_ok(&r)) {
            match action {
                recovery::Action::DisableAutostart => {
                    util::reg_delete(HKEY_CURRENT_USER, RUN, smooth_core::APP_ID);
                    util::reg_delete(HKEY_CURRENT_USER, APPROVED, smooth_core::APP_ID);
                }
                recovery::Action::KeepRecordForSafeMode => {}
                recovery::Action::RestoreTaskbar => {}
                recovery::Action::RemoveShellRegistration => {}
            }
        }
    }
    // Shell Launcher removal does not depend on a readable recovery record. This uses the
    // current user SID, so it only ever removes the caller's own registration.
    if std::env::var_os("WISP_TEST").is_some() {
        println!("(test mode: Shell Launcher registration left untouched)");
    } else {
        println!("Shell Launcher: {}", shellreg::disable_for_recovery());
    }
    // Always clear Wisp's own startup entry; never touch another product's value.
    if std::env::var_os("WISP_TEST").is_none() {
        util::reg_delete(HKEY_CURRENT_USER, RUN, smooth_core::APP_ID);
        util::reg_delete(HKEY_CURRENT_USER, APPROVED, smooth_core::APP_ID);
    } else {
        println!("(test mode: startup registry values left untouched)");
    }
    if taskbar::hidden() {
        println!("Taskbar restore was requested, but Explorer has not answered yet or is not running.");
        println!("Start Explorer (or sign out and back in), then run wisp-recover --restore again.");
        println!("Wisp's startup entry is off; Wisp will not restart by itself.");
    } else {
        println!("Windows taskbar is in its normal state. Wisp's startup entry is off. Safe to run again.");
    }
    0
}

fn reset_config() -> i32 {
    let dir = data();
    let cfg = dir.join("config.toml");
    if cfg.exists() {
        let moved = dir.join(format!("config.toml.damaged-{}", stamp()));
        if let Err(e) = std::fs::rename(&cfg, &moved) {
            eprintln!("Could not move the damaged config aside: {e}");
            return 1;
        }
        println!("Moved damaged config to {}", moved.display());
    }
    let mut backups: Vec<PathBuf> =
        std::fs::read_dir(&dir).ok().into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("config.toml.backup-"))).collect();
    backups.sort();
    if let Some(best) = backups.last() {
        match std::fs::copy(best, &cfg) {
            Ok(_) => println!("Restored config from {}", best.display()),
            Err(e) => {
                eprintln!("Could not restore {}: {e}", best.display());
                return 1;
            }
        }
    } else {
        println!("No backup config found; Wisp will start with its safe defaults.");
    }
    let _ = std::fs::remove_file(recovery::path(&dir));
    let mut consent = core_standalone::load_consent(&dir);
    if consent.enabled {
        consent.enabled = false;
        let _ = core_standalone::save_json(&core_standalone::consent_path(&dir), &consent);
        println!("Standalone consent is off.");
    }
    if std::env::var_os("WISP_TEST").is_some() {
        println!("(test mode: Shell Launcher registration left untouched)");
    } else {
        println!("Shell Launcher: {}", shellreg::disable_for_recovery());
    }
    println!("Recovery record cleared. Optional features stay off until you switch them on.");
    0
}

fn diagnose() -> i32 {
    let dir = data();
    let edition = util::edition_id();
    println!(
        "product={} version={} edition={} session={} standalone_supported={}",
        smooth_core::APP,
        env!("CARGO_PKG_VERSION"),
        if edition.is_empty() { "unknown" } else { &edition },
        util::session_id(),
        mode::edition_supports_standalone(&edition)
    );
    println!("data_dir_exists={} config_exists={} config_valid={}", dir.exists(), dir.join("config.toml").exists(), config_valid(&dir.join("config.toml")));
    println!("taskbar_note={} crash_log={}", taskbar::hidden(), dir.join("crash.txt").exists());
    let consent = core_standalone::load_consent(&dir);
    let validation = core_standalone::load_validation(&dir);
    println!("standalone_consent={} standalone_validation={} user_sid_present={}", consent.enabled, validation.passed, !shellreg::user_sid().is_empty());
    if let Ok(r) = recovery::load(&dir) {
        println!(
            "record: product={} version={} schema={} ready={} attempts={} owner_matches={} sid_matches={}",
            r.product,
            r.version,
            r.schema,
            r.ready,
            r.attempts,
            owner_ok(&r),
            r.sid.eq_ignore_ascii_case(&shellreg::user_sid())
        );
    }
    println!("Diagnostics contain no window titles, notification text, clipboard data or screenshots.");
    0
}

fn config_valid(p: &Path) -> bool {
    smooth_core::profile::valid_config(p)
}

fn capabilities() -> i32 {
    let edition = util::edition_id();
    let sup = mode::edition_supports_standalone(&edition);
    println!("mode          | owner        | taskbar hide | keys | work area | status on this PC");
    println!("preview       | {} | no           | no   | no        | supported", smooth_core::APP);
    println!("compatible    | {} | Explorer     | yes* | yes*      | supported (*per user setting)", smooth_core::APP);
    println!(
        "standalone    | {} | Windows only | yes* | yes*      | {} on {}",
        smooth_core::APP,
        if sup { "experimental, not enabled in this build" } else { "unsupported" },
        if edition.is_empty() { "unknown edition" } else { &edition }
    );
    println!("Windows owns the lock screen, Ctrl+Alt+Delete, UAC secure desktop, credential prompts, servicing, drivers, DWM and policy.");
    0
}
