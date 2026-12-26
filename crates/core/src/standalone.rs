//! Standalone shell model: consent, readiness gates, registration plan, desktop items and
//! session events. Everything here is pure so it can be tested without touching Windows.
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONSENT_FILE: &str = "standalone.json";
pub const VALIDATION_FILE: &str = "standalone-validation.json";
/// After this many unclean starts the wrapper refuses to run the shell and rolls back.
pub const MAX_UNCLEAN_ATTEMPTS: u32 = 3;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Validation {
    pub passed: bool,
    pub edition: String,
    pub date: String,
    pub host: String,
    #[serde(default)]
    pub checks: Vec<String>,
}

/// Explicit opt-in record. Written only after a passing validation and a supported edition.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Consent {
    pub enabled: bool,
    pub edition: String,
    pub shell_exe: String,
    pub enabled_at: i64,
}

pub fn consent_path(dir: &Path) -> PathBuf {
    dir.join(CONSENT_FILE)
}
pub fn validation_path(dir: &Path) -> PathBuf {
    dir.join(VALIDATION_FILE)
}

pub fn load_json<T: DeserializeOwned + Default>(p: &Path) -> T {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn save_json<T: Serialize>(p: &Path, v: &T) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    crate::store::write_atomic(p, text.as_bytes()).map_err(|e| e.to_string())
}
pub fn load_consent(dir: &Path) -> Consent {
    load_json(&consent_path(dir))
}
pub fn load_validation(dir: &Path) -> Validation {
    load_json(&validation_path(dir))
}

/// One unmet safeguard. Enabling or starting standalone requires an empty list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    UnsupportedEdition,
    SafeMode,
    NotElevated,
    NotValidated,
    ValidationMismatch,
    NotConsented,
    NotRegistered,
    LauncherProof,
    TooManyFailures,
}

impl Gate {
    pub fn text(self) -> &'static str {
        match self {
            Gate::UnsupportedEdition => "Microsoft Shell Launcher is not supported on this Windows edition.",
            Gate::SafeMode => "Windows is in Safe Mode; standalone shell mode never starts there.",
            Gate::NotElevated => "Administrator rights are needed to register or remove Shell Launcher.",
            Gate::NotValidated => "No passing VM validation record exists for this build.",
            Gate::ValidationMismatch => "The VM validation record was made on a different Windows edition.",
            Gate::NotConsented => "Standalone mode is not enabled by the user.",
            Gate::NotRegistered => "The Shell Launcher registration is missing or disabled.",
            Gate::LauncherProof => "The shell process was not started by the standalone launcher.",
            Gate::TooManyFailures => "The shell failed to start cleanly too many times; startup is blocked.",
        }
    }
}

pub fn validation_ok(v: &Validation, edition: &str) -> bool {
    v.passed && !v.date.trim().is_empty() && !v.edition.trim().is_empty() && v.edition.eq_ignore_ascii_case(edition.trim())
}

fn edition_base(edition: &str, safe_boot: bool) -> Vec<Gate> {
    let mut g = Vec::new();
    if crate::mode::standalone_block_reason(edition).is_some() {
        g.push(Gate::UnsupportedEdition);
    }
    if safe_boot {
        g.push(Gate::SafeMode);
    }
    g
}

/// Gates for `--standalone-enable` (before Shell Launcher is touched).
pub fn registration_gates(edition: &str, v: &Validation, safe_boot: bool, elevated: bool) -> Vec<Gate> {
    let mut g = edition_base(edition, safe_boot);
    if !elevated {
        g.push(Gate::NotElevated);
    }
    if !v.passed || v.date.trim().is_empty() || v.edition.trim().is_empty() {
        g.push(Gate::NotValidated);
    } else if !validation_ok(v, edition) {
        g.push(Gate::ValidationMismatch);
    }
    g
}

/// Gates for starting a standalone shell session inside wisp.exe.
pub fn session_gates(edition: &str, c: &Consent, v: &Validation, safe_boot: bool, launched_by_wrapper: bool, registered: Option<bool>, unclean_attempts: u32) -> Vec<Gate> {
    let mut g = edition_base(edition, safe_boot);
    if !validation_ok(v, edition) {
        if v.passed && !v.date.trim().is_empty() && !v.edition.trim().is_empty() {
            g.push(Gate::ValidationMismatch);
        } else {
            g.push(Gate::NotValidated);
        }
    }
    if !c.enabled || !c.edition.eq_ignore_ascii_case(edition.trim()) {
        g.push(Gate::NotConsented);
    }
    if registered != Some(true) {
        g.push(Gate::NotRegistered);
    }
    if !launched_by_wrapper {
        g.push(Gate::LauncherProof);
    }
    if unclean_attempts >= MAX_UNCLEAN_ATTEMPTS {
        g.push(Gate::TooManyFailures);
    }
    g
}

/// Orderly shutdown and power actions. The shell only ever locks, signs out or shuts down
/// through the documented Windows calls; it cannot bypass sign-in or security UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    Lock,
    Unlock,
    SignIn,
    SignOut,
    Suspend,
    Resume,
    DisplayChange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    SaveState,
    RebuildDesktop,
    ReloadShell,
}

pub fn on_session_event(e: SessionEvent) -> &'static [SessionAction] {
    match e {
        SessionEvent::Lock | SessionEvent::SignOut | SessionEvent::Suspend => &[SessionAction::SaveState],
        SessionEvent::Unlock => &[SessionAction::ReloadShell],
        SessionEvent::SignIn => &[SessionAction::ReloadShell, SessionAction::RebuildDesktop],
        SessionEvent::Resume | SessionEvent::DisplayChange => &[SessionAction::RebuildDesktop],
    }
}

/// A file or folder shown on the Wisp desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopItem {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// What Windows' own desktop shows: user Desktop first, then the shared Public Desktop.
/// Shortcuts are ordinary files; `desktop.ini` and hidden names are skipped.
pub fn scan_desktop(dirs: &[PathBuf]) -> Vec<DesktopItem> {
    let mut out: Vec<DesktopItem> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let lower = name.to_ascii_lowercase();
            if lower == "desktop.ini" || name.starts_with('.') || name.starts_with('~') || !seen.insert(lower) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            out.push(DesktopItem { name, path: e.path().to_string_lossy().into_owned(), folder: meta.is_dir() });
        }
    }
    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()).then(a.name.cmp(&b.name)));
    out
}

/// Grid cell `(column, row)` of each item, filling columns top to bottom.
pub fn grid_cells(count: usize, rows: usize) -> Vec<(usize, usize)> {
    let rows = rows.max(1);
    (0..count).map(|i| (i / rows, i % rows)).collect()
}

/// Which cell is under a point, given the grid origin and cell size (no gaps).
pub fn hit_test(cols: usize, rows: usize, origin: (f32, f32), cell: (f32, f32), point: (f32, f32)) -> Option<usize> {
    if point.0 < origin.0 || point.1 < origin.1 || cell.0 <= 0.0 || cell.1 <= 0.0 {
        return None;
    }
    let col = ((point.0 - origin.0) / cell.0).floor() as usize;
    let row = ((point.1 - origin.1) / cell.1).floor() as usize;
    if col < cols && row < rows {
        Some(col * rows + row)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Validation {
        Validation { passed: true, edition: "Enterprise".into(), date: "2026-12-26".into(), host: "vm-test".into(), checks: vec!["sign-in".into()] }
    }
    fn consent() -> Consent {
        Consent { enabled: true, edition: "Enterprise".into(), shell_exe: r"C:\Apps\wisp-standalone.exe".into(), enabled_at: 1 }
    }

    #[test]
    fn home_cannot_register_even_with_validation() {
        let mut v = good();
        v.edition = "Core".into();
        let g = registration_gates("Core", &v, false, true);
        assert!(g.contains(&Gate::UnsupportedEdition));
        assert!(session_gates("Core", &Consent { edition: "Core".into(), ..consent() }, &v, false, true, Some(true), 0).contains(&Gate::UnsupportedEdition));
    }

    #[test]
    fn registration_needs_admin_safe_boot_off_and_matching_validation() {
        assert!(registration_gates("Enterprise", &good(), false, true).is_empty());
        assert!(registration_gates("Enterprise", &good(), false, false).contains(&Gate::NotElevated));
        assert!(registration_gates("Enterprise", &good(), true, true).contains(&Gate::SafeMode));
        let mut v = good();
        v.passed = false;
        assert!(registration_gates("Enterprise", &v, false, true).contains(&Gate::NotValidated));
        let mut v = good();
        v.edition = "Education".into();
        assert!(registration_gates("Enterprise", &v, false, true).contains(&Gate::ValidationMismatch));
        let mut v = good();
        v.date.clear();
        assert!(registration_gates("Enterprise", &v, false, true).contains(&Gate::NotValidated));
    }

    #[test]
    fn session_needs_every_safeguard() {
        assert!(session_gates("Enterprise", &consent(), &good(), false, true, Some(true), 0).is_empty());
        let g = session_gates("Enterprise", &consent(), &good(), false, false, Some(true), 0);
        assert_eq!(g, vec![Gate::LauncherProof]);
        let g = session_gates("Enterprise", &consent(), &good(), false, true, Some(false), 0);
        assert_eq!(g, vec![Gate::NotRegistered]);
        let g = session_gates("Enterprise", &consent(), &good(), true, true, Some(true), 0);
        assert!(g.contains(&Gate::SafeMode));
        let g = session_gates("Enterprise", &Consent::default(), &good(), false, true, Some(true), 0);
        assert!(g.contains(&Gate::NotConsented));
        let g = session_gates("Enterprise", &Consent { edition: "Education".into(), ..consent() }, &good(), false, true, Some(true), 0);
        assert!(g.contains(&Gate::NotConsented));
        let g = session_gates("Enterprise", &consent(), &good(), false, true, Some(true), MAX_UNCLEAN_ATTEMPTS);
        assert_eq!(g, vec![Gate::TooManyFailures]);
    }

    #[test]
    fn consent_and_validation_round_trip() {
        let dir = std::env::temp_dir().join(format!("wisp-standalone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        save_json(&consent_path(&dir), &consent()).unwrap();
        save_json(&validation_path(&dir), &good()).unwrap();
        assert_eq!(load_consent(&dir), consent());
        assert_eq!(load_validation(&dir), good());
        assert!(validation_ok(&load_validation(&dir), "enterprise"));
        assert!(!validation_ok(&load_validation(&dir), "Education"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn desktop_scan_sorts_dedupes_and_skips_metadata() {
        let base = std::env::temp_dir().join(format!("wisp-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (user, public) = (base.join("user"), base.join("public"));
        std::fs::create_dir_all(user.join("Projects")).unwrap();
        std::fs::create_dir_all(&public).unwrap();
        std::fs::write(user.join("b.txt"), "x").unwrap();
        std::fs::write(user.join("A.lnk"), "x").unwrap();
        std::fs::write(user.join("desktop.ini"), "x").unwrap();
        std::fs::write(user.join(".hidden"), "x").unwrap();
        std::fs::write(public.join("b.txt"), "x").unwrap();
        std::fs::write(public.join("Shared.url"), "x").unwrap();
        let items = scan_desktop(&[user.clone(), public]);
        let names: Vec<_> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["A.lnk", "b.txt", "Projects", "Shared.url"]);
        assert!(items[2].folder);
        assert!(!items[0].folder);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn grid_and_hit_test_agree() {
        let cells = grid_cells(5, 3);
        assert_eq!(cells, vec![(0, 0), (0, 1), (0, 2), (1, 0), (1, 1)]);
        let cell = (100.0, 90.0);
        assert_eq!(hit_test(3, 3, (20.0, 30.0), cell, (25.0, 35.0)), Some(0));
        assert_eq!(hit_test(3, 3, (20.0, 30.0), cell, (125.0, 125.0)), Some(4));
        assert_eq!(hit_test(3, 3, (20.0, 30.0), cell, (10.0, 30.0)), None);
        assert_eq!(hit_test(3, 3, (20.0, 30.0), cell, (330.0, 30.0)), None);
    }

    #[test]
    fn session_events_save_or_rebuild() {
        assert_eq!(on_session_event(SessionEvent::Lock), &[SessionAction::SaveState]);
        assert!(on_session_event(SessionEvent::SignIn).contains(&SessionAction::RebuildDesktop));
        assert_eq!(on_session_event(SessionEvent::DisplayChange), &[SessionAction::RebuildDesktop]);
        assert_eq!(on_session_event(SessionEvent::SignOut), &[SessionAction::SaveState]);
    }
}
