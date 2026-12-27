//! Exercises the recovery utility against an isolated profile folder.
//! WISP_TEST keeps --restore from touching the real startup registry values.
use std::path::PathBuf;
use std::process::Command;

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisp-recover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(home: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_wisp-recover")).args(args).env("WISP_HOME", home).env("WISP_TEST", "1").output().unwrap()
}

#[test]
fn status_diagnose_and_capabilities_work_without_profile() {
    let home = sandbox("status");
    let s = run(&home, &["--status"]);
    assert!(s.status.success());
    let text = String::from_utf8_lossy(&s.stdout);
    assert!(text.contains(concat!("Wisp ", env!("CARGO_PKG_VERSION"))), "{text}");
    assert!(text.contains("Data folder:"), "{text}");
    let d = run(&home, &["--diagnose"]);
    assert!(d.status.success());
    let text = String::from_utf8_lossy(&d.stdout);
    assert!(text.contains(concat!("product=Wisp version=", env!("CARGO_PKG_VERSION"))), "{text}");
    let c = run(&home, &["--capabilities"]);
    assert!(c.status.success());
    assert!(String::from_utf8_lossy(&c.stdout).contains("standalone"));
    let bad = run(&home, &["--nonsense"]);
    assert_eq!(bad.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(home);
}

fn wisp(home: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_wisp")).args(args).env("WISP_HOME", home).env("WISP_TEST", "1").output().unwrap()
}

#[test]
fn standalone_cli_is_gated_and_reversible_without_registration() {
    let home = sandbox("standalone");
    let st = wisp(&home, &["--standalone-status"]);
    assert!(st.status.success());
    let text = String::from_utf8_lossy(&st.stdout);
    assert!(text.contains("VM validation:"), "{text}");
    assert!(text.contains("Registration gates: blocked"), "{text}");
    // Home cannot register, even with --yes and a validation file present.
    std::fs::write(home.join("standalone-validation.json"), r#"{"passed":true,"edition":"Core","date":"2026-12-26","host":"vm","checks":[]}"#).unwrap();
    let check = wisp(&home, &["--standalone"]);
    assert_eq!(check.status.code(), Some(3));
    let enable = wisp(&home, &["--standalone-enable", "--yes"]);
    assert_eq!(enable.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&enable.stderr).contains("refused"));
    let session = wisp(&home, &["--standalone-session"]);
    assert_eq!(session.status.code(), Some(3));
    assert!(!home.join("standalone.json").exists(), "a refused enable must not write consent");
    let disable = wisp(&home, &["--standalone-disable"]);
    assert!(disable.status.success());
    let consent = std::fs::read_to_string(home.join("standalone.json")).unwrap();
    assert!(consent.contains("\"enabled\": false"), "{consent}");
    let help = String::from_utf8_lossy(&wisp(&home, &["--help"]).stdout).to_string();
    assert!(help.contains("--standalone-enable"));
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn restore_is_repeatable_and_reset_keeps_damaged_config() {
    let home = sandbox("reset");
    smooth_core::recovery::save(&home, &Default::default()).unwrap();
    for _ in 0..2 {
        let r = run(&home, &["--restore"]);
        assert!(r.status.success());
        assert!(String::from_utf8_lossy(&r.stdout).contains("startup registry values untouched"));
    }
    // A damaged config is moved aside, and the newest backup is restored.
    std::fs::write(home.join("config.toml.backup-100"), "[look]\ntheme = \"light\"\n").unwrap();
    std::fs::write(home.join("config.toml"), "[look\ntheme = ").unwrap();
    let r = run(&home, &["--reset-config"]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(std::fs::read_to_string(home.join("config.toml")).unwrap().contains("light"));
    let damaged: Vec<_> = std::fs::read_dir(&home).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("config.toml.damaged-")).collect();
    assert_eq!(damaged.len(), 1);
    assert!(!home.join("recovery.json").exists());
    // With no backup at all, the tool still succeeds and leaves defaults to be used.
    let empty = sandbox("nobackup");
    std::fs::write(empty.join("config.toml"), "broken").unwrap();
    let r = run(&empty, &["--reset-config"]);
    assert!(r.status.success());
    assert!(!empty.join("config.toml").exists());
    let _ = std::fs::remove_dir_all(empty);
    let _ = std::fs::remove_dir_all(home);
}
