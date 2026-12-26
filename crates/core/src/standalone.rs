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
    // Windows PowerShell 5.1 writes UTF-8 with a byte order mark. Accept it.
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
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

/// Why a rename was refused. The desktop layer shows this text to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameError {
    Empty,
    InvalidChars,
    ReservedName,
    TooLong,
    SameName,
    Exists,
    Missing,
    NotAllowed,
    Io(String),
}

impl RenameError {
    pub fn text(&self) -> &str {
        match self {
            RenameError::Empty => "Type a name.",
            RenameError::InvalidChars => "A name cannot contain \\ / : * ? \" < > | or end with a dot or space.",
            RenameError::ReservedName => "Windows reserves this name.",
            RenameError::TooLong => "This name is too long.",
            RenameError::SameName => "The name did not change.",
            RenameError::Exists => "An item with this name already exists.",
            RenameError::Missing => "The item no longer exists.",
            RenameError::NotAllowed => "This item is not a direct child of a Desktop folder.",
            RenameError::Io(e) => e,
        }
    }
}

/// Why a delete was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeleteError {
    Missing,
    NotAllowed,
    Io(String),
}

impl DeleteError {
    pub fn text(&self) -> &str {
        match self {
            DeleteError::Missing => "The item no longer exists.",
            DeleteError::NotAllowed => "This item is not a direct child of a Desktop folder.",
            DeleteError::Io(e) => e,
        }
    }
}

fn reserved_dos(stem: &str) -> bool {
    let up = stem.to_ascii_uppercase();
    matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ((up.starts_with("COM") || up.starts_with("LPT")) && up.len() == 4 && up.as_bytes()[3].is_ascii_digit() && up.as_bytes()[3] != b'0')
}

/// Check a new item name. Returns the trimmed name, or the reason it is not allowed.
pub fn clean_name(name: &str) -> Result<&str, RenameError> {
    let n = name.trim();
    if n.is_empty() {
        return Err(RenameError::Empty);
    }
    if n.chars().count() > 255 {
        return Err(RenameError::TooLong);
    }
    if n.ends_with('.') || n.ends_with(' ') || n.starts_with(' ') {
        return Err(RenameError::InvalidChars);
    }
    if n.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        return Err(RenameError::InvalidChars);
    }
    if n == "." || n == ".." {
        return Err(RenameError::InvalidChars);
    }
    let lower = n.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    if lower == "desktop.ini" || reserved_dos(stem) {
        return Err(RenameError::ReservedName);
    }
    Ok(n)
}

/// A path is allowed only when it exists and its parent is one of the Desktop roots.
fn direct_child(path: &Path, roots: &[PathBuf]) -> bool {
    if path.file_name().is_none() || !path.exists() {
        return false;
    }
    let Some(parent) = path.parent().and_then(|p| std::fs::canonicalize(p).ok()) else { return false };
    roots.iter().any(|r| std::fs::canonicalize(r).ok().as_deref() == Some(parent.as_path()))
}

/// Rename one item inside its Desktop folder. It does not move items between folders.
pub fn rename_item(path: &Path, new_name: &str, roots: &[PathBuf]) -> Result<PathBuf, RenameError> {
    let name = clean_name(new_name)?;
    if !path.exists() {
        return Err(RenameError::Missing);
    }
    if !direct_child(path, roots) {
        return Err(RenameError::NotAllowed);
    }
    let old = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if old == name {
        return Err(RenameError::SameName);
    }
    let parent = path.parent().ok_or(RenameError::NotAllowed)?;
    let target = parent.join(name);
    if !old.eq_ignore_ascii_case(name) && target.exists() {
        return Err(RenameError::Exists);
    }
    std::fs::rename(path, &target).map_err(|e| RenameError::Io(e.to_string()))?;
    Ok(target)
}

/// Check that one item may be deleted. Deletion itself moves the item to the Recycle Bin.
pub fn check_delete(path: &Path, roots: &[PathBuf]) -> Result<(), DeleteError> {
    if !path.exists() {
        return Err(DeleteError::Missing);
    }
    if !direct_child(path, roots) {
        return Err(DeleteError::NotAllowed);
    }
    Ok(())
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
    fn validation_with_byte_order_mark_is_read() {
        let dir = std::env::temp_dir().join(format!("wisp-standalone-bom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!("{}{}", '\u{feff}', serde_json::to_string(&good()).unwrap());
        std::fs::write(validation_path(&dir), text).unwrap();
        assert!(validation_ok(&load_validation(&dir), "Enterprise"));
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

    fn desktop_fixture(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("wisp-desktopops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let desktop = base.join("Desktop");
        std::fs::create_dir_all(desktop.join("Folder")).unwrap();
        std::fs::write(desktop.join("notes.txt"), "x").unwrap();
        std::fs::write(desktop.join("taken.txt"), "x").unwrap();
        std::fs::write(base.join("outside.txt"), "x").unwrap();
        (base, desktop)
    }

    #[test]
    fn clean_name_rules() {
        assert_eq!(clean_name("  Report.txt  "), Ok("Report.txt"));
        assert_eq!(clean_name("   "), Err(RenameError::Empty));
        assert_eq!(clean_name("a/b.txt"), Err(RenameError::InvalidChars));
        assert_eq!(clean_name("a:b.txt"), Err(RenameError::InvalidChars));
        assert_eq!(clean_name("what?.txt"), Err(RenameError::InvalidChars));
        assert_eq!(clean_name("dots..."), Err(RenameError::InvalidChars));
        assert_eq!(clean_name("."), Err(RenameError::InvalidChars));
        assert_eq!(clean_name(".."), Err(RenameError::InvalidChars));
        assert_eq!(clean_name("desktop.ini"), Err(RenameError::ReservedName));
        assert_eq!(clean_name("Desktop.INI"), Err(RenameError::ReservedName));
        assert_eq!(clean_name("CON"), Err(RenameError::ReservedName));
        assert_eq!(clean_name("con.txt"), Err(RenameError::ReservedName));
        assert_eq!(clean_name("COM1"), Err(RenameError::ReservedName));
        assert_eq!(clean_name("COM0"), Ok("COM0"));
        assert_eq!(clean_name(&"a".repeat(256)), Err(RenameError::TooLong));
        let long = "a".repeat(255);
        assert_eq!(clean_name(&long), Ok(long.as_str()));
        assert_eq!(clean_name("new\tline"), Err(RenameError::InvalidChars));
    }

    #[test]
    fn rename_file_and_folder_inside_desktop() {
        let (base, desktop) = desktop_fixture("rename");
        let roots = vec![desktop.clone()];
        let notes = desktop.join("notes.txt");
        let new = rename_item(&notes, " Report.txt ", &roots).unwrap();
        assert_eq!(new, desktop.join("Report.txt"));
        assert!(new.exists());
        assert!(!notes.exists());
        let folder = desktop.join("Folder");
        let moved = rename_item(&folder, "Folder 2", &roots).unwrap();
        assert!(moved.is_dir());
        assert!(!folder.exists());
        // Case-only rename keeps the same item.
        let case = rename_item(&new, "report.TXT", &roots).unwrap();
        assert!(case.exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn rename_refuses_bad_names_and_outside_paths() {
        let (base, desktop) = desktop_fixture("rename-err");
        let roots = vec![desktop.clone()];
        let notes = desktop.join("notes.txt");
        assert_eq!(rename_item(&notes, "", &roots), Err(RenameError::Empty));
        assert_eq!(rename_item(&notes, "notes.txt", &roots), Err(RenameError::SameName));
        assert_eq!(rename_item(&notes, "taken.txt", &roots), Err(RenameError::Exists));
        assert_eq!(rename_item(&notes, "a/b", &roots), Err(RenameError::InvalidChars));
        assert_eq!(rename_item(&notes, "desktop.ini", &roots), Err(RenameError::ReservedName));
        assert_eq!(rename_item(&desktop.join("gone.txt"), "x.txt", &roots), Err(RenameError::Missing));
        let outside = base.join("outside.txt");
        assert_eq!(rename_item(&outside, "renamed.txt", &roots), Err(RenameError::NotAllowed));
        assert!(outside.exists());
        // Nested items are not direct children; rename never moves across folders.
        let nested = desktop.join("Folder").join("x.txt");
        std::fs::write(&nested, "x").unwrap();
        assert_eq!(rename_item(&nested, "y.txt", &roots), Err(RenameError::NotAllowed));
        assert_eq!(rename_item(&desktop, "Desktop2", &roots), Err(RenameError::NotAllowed));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn delete_check_allows_direct_children_only() {
        let (base, desktop) = desktop_fixture("delete");
        let roots = vec![desktop.clone()];
        assert_eq!(check_delete(&desktop.join("notes.txt"), &roots), Ok(()));
        assert_eq!(check_delete(&desktop.join("Folder"), &roots), Ok(()));
        assert_eq!(check_delete(&desktop.join("gone.txt"), &roots), Err(DeleteError::Missing));
        assert_eq!(check_delete(&base.join("outside.txt"), &roots), Err(DeleteError::NotAllowed));
        assert_eq!(check_delete(&desktop, &roots), Err(DeleteError::NotAllowed));
        assert_eq!(check_delete(&base, &roots), Err(DeleteError::NotAllowed));
        let nested = desktop.join("Folder").join("x.txt");
        std::fs::write(&nested, "x").unwrap();
        assert_eq!(check_delete(&nested, &roots), Err(DeleteError::NotAllowed));
        let _ = std::fs::remove_dir_all(base);
    }
}
