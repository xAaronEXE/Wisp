//! Legacy-profile protection and explicit, reversible preference import.
//!
//! The older customized Wisp 0.5.0 profile lives in `%LOCALAPPDATA%\Wisp`. The full
//! Wisp product uses `%LOCALAPPDATA%\WispDesktop` and never reads or writes that
//! legacy folder unless the user asks to import non-sensitive preferences.
use crate::config::Config;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Fields that an explicit import is allowed to copy. Everything else stays behind.
pub const IMPORTABLE: &[&str] = &[
    "general.name",
    "general.size",
    "general.clock",
    "general.week_starts_monday",
    "general.language",
    "look.theme",
    "look.glass",
    "look.tint",
    "look.accent",
    "look.font",
    "look.style",
    "look.speed",
    "look.marquee",
    "look.album_colour",
    "bar.edge",
    "bar.order",
    "bar.all_screens",
    "bar.apps_on",
    "bar.floating_panels",
    "bar.hide",
    "bar.reserve_space",
    "bar.icon_size",
    "bar.magnify",
    "bar.labels",
    "bar.disk",
    "bar.pins",
    "bar.start_pins",
    "bar.hidden_apps",
    "bar.icons",
    "bar.tray_pins",
    "weather.units",
    "search.engine",
    "search.files",
    "search.recent",
    "search.all_apps",
];

/// Fields that are never imported, even if they exist in the source profile.
pub const NEVER_IMPORTED: &[&str] = &[
    "feeds.clipboard",
    "feeds.screen_time",
    "feeds.github",
    "feeds.calendars",
    "ai.t3",
    "ai.codex",
    "ai.sources",
    "ai.accounts",
    "alerts.codes",
    "alerts.shots",
    "alerts.in_pill",
    "alerts.agents",
    "alerts.muted",
    "home.notifications",
    "stash.json (clipboard history and pictures)",
    "notes (notification text)",
    "screen.json (screen time)",
    "todos.json / events.json / timer.json",
    "login codes, credentials, Claude hook and AI account files",
];

/// The old customized Wisp profile, if it is present under `base`.
pub fn legacy_profile(base: &Path) -> Option<PathBuf> {
    let p = base.join("Wisp");
    p.is_dir().then_some(p)
}

/// Copy only the allow-listed preference fields from `src` into `dest`.
/// Returns the names of the fields that were copied.
pub fn apply_import(dest: &mut Config, src: &Config) -> Vec<String> {
    let mut done = Vec::new();
    dest.general.name = src.general.name.clone();
    dest.general.size = src.general.size;
    dest.general.clock = src.general.clock;
    dest.general.week_starts_monday = src.general.week_starts_monday;
    dest.general.language = src.general.language;
    dest.look = src.look.clone();
    dest.bar.edge = src.bar.edge;
    dest.bar.order = src.bar.order.clone();
    dest.bar.all_screens = src.bar.all_screens;
    dest.bar.apps_on = src.bar.apps_on;
    dest.bar.floating_panels = src.bar.floating_panels;
    dest.bar.hide = src.bar.hide;
    dest.bar.reserve_space = src.bar.reserve_space;
    dest.bar.icon_size = src.bar.icon_size;
    dest.bar.magnify = src.bar.magnify;
    dest.bar.labels = src.bar.labels;
    dest.bar.disk = src.bar.disk;
    dest.bar.pins = src.bar.pins.clone();
    dest.bar.start_pins = src.bar.start_pins.clone();
    dest.bar.hidden_apps = src.bar.hidden_apps.clone();
    dest.bar.icons = src.bar.icons.clone();
    dest.bar.tray_pins = src.bar.tray_pins.clone();
    dest.weather.units = src.weather.units;
    dest.search.engine = src.search.engine;
    dest.search.files = src.search.files;
    dest.search.recent = src.search.recent;
    dest.search.all_apps = src.search.all_apps;
    dest.repair();
    done.extend(IMPORTABLE.iter().map(|s| s.to_string()));
    done
}

fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Whether a config file is readable TOML. Used by the recovery tool.
pub fn valid_config(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|t| t.parse::<toml::Table>().is_ok())
}

/// Explicit import from `src_dir/config.toml` into `dest_dir/config.toml`.
/// The destination config is backed up first. Never touches the legacy profile.
pub fn import_from_dirs(src_dir: &Path, dest_dir: &Path) -> Result<Vec<String>, String> {
    if src_dir.exists() && dest_dir.exists() && src_dir.canonicalize().ok() == dest_dir.canonicalize().ok() {
        return Err("The source and destination profile are the same.".into());
    }
    let src_file = src_dir.join("config.toml");
    let text = std::fs::read_to_string(&src_file).map_err(|e| format!("Cannot read {}: {e}", src_file.display()))?;
    if text.parse::<toml::Table>().is_err() {
        return Err(format!("{} is not valid TOML; nothing was imported.", src_file.display()));
    }
    let src = Config::parse(&text);
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest_file = dest_dir.join("config.toml");
    if dest_file.exists() {
        let backup = dest_dir.join(format!("config.toml.backup-{}", stamp()));
        std::fs::copy(&dest_file, &backup).map_err(|e| format!("Cannot back up the destination: {e}"))?;
    }
    let mut dest = Config::load(&dest_file);
    let done = apply_import(&mut dest, &src);
    dest.save(&dest_file).map_err(|e| e.to_string())?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisp-profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn import_copies_allow_list_only() {
        let src = Config::parse(
            r#"
[general]
name = "Ola"
[look]
theme = "light"
[bar]
pins = ["app:a"]
[feeds]
clipboard = true
screen_time = true
github = "someone"
[alerts]
codes = true
shots = true
[home]
notifications = true
[ai]
t3 = true
codex = true
"#,
        );
        // The fixture parses cleanly; check the source really carries the imported values.
        assert_eq!(src.general.name, "Ola");
        assert_eq!(src.bar.pins.as_deref(), Some(&["app:a".to_string()][..]));
        let mut dest = Config::default();
        let done = apply_import(&mut dest, &src);
        assert!(done.iter().any(|f| f == "look.theme"));
        assert_eq!(dest.general.name, "Ola");
        assert_eq!(dest.look.theme, smooth_core_theme(&src));
        assert_eq!(dest.bar.pins.as_deref(), Some(&["app:a".to_string()][..]));
        // Private settings stay at the destination's safe defaults.
        assert!(!dest.feeds.clipboard && !dest.feeds.screen_time && dest.feeds.github.is_empty());
        assert!(!dest.alerts.codes && !dest.alerts.shots);
        assert!(!dest.home.notifications);
        assert!(!dest.ai.t3 && !dest.ai.codex && dest.ai.accounts.is_empty());
        for never in NEVER_IMPORTED {
            assert!(!IMPORTABLE.contains(never), "{never} must not be importable");
        }
    }

    fn smooth_core_theme(c: &Config) -> crate::config::Theme {
        c.look.theme
    }

    #[test]
    fn import_backs_up_destination_and_rejects_bad_source() {
        let base = temp("import");
        let src = base.join("src");
        let dest = base.join("dest");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(src.join("config.toml"), "[look]\ntheme = \"light\"\n").unwrap();
        std::fs::write(dest.join("config.toml"), "[look]\ntheme = \"dark\"\n[general]\nname = \"Old\"\n").unwrap();

        let fields = import_from_dirs(&src, &dest).unwrap();
        assert!(fields.contains(&"look.theme".to_string()));
        let loaded = Config::load(&dest.join("config.toml"));
        assert_eq!(loaded.look.theme, crate::config::Theme::Light);
        assert_eq!(loaded.general.name, "");
        assert_eq!(loaded.look.theme, crate::config::Theme::Light);
        let backups: Vec<_> = std::fs::read_dir(&dest).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("config.toml.backup-")).collect();
        assert_eq!(backups.len(), 1);
        assert!(Config::load(&backups[0].path()).look.theme == crate::config::Theme::Dark);

        // A broken source must not change anything.
        std::fs::write(src.join("config.toml"), "[look\ntheme = 1").unwrap();
        assert!(import_from_dirs(&src, &dest).is_err());
        assert_eq!(Config::load(&dest.join("config.toml")).look.theme, crate::config::Theme::Light);
        // Importing a profile into itself is refused.
        assert!(import_from_dirs(&dest, &dest).is_err());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn legacy_profile_is_detected_but_never_used_as_destination() {
        let base = temp("legacy");
        assert_eq!(legacy_profile(&base), None);
        std::fs::create_dir_all(base.join("Wisp")).unwrap();
        assert_eq!(legacy_profile(&base), Some(base.join("Wisp")));
        assert_ne!(base.join(crate::APP_ID), base.join("Wisp"));
        let _ = std::fs::remove_dir_all(base);
    }
}
