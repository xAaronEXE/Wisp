use std::process::Command;

const SHELL: &str = env!("CARGO_BIN_EXE_wisp");

#[test]
fn browser_bridge_accepts_framed_quota_and_returns_acknowledgement() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!("wisp-browser-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut child =
        Command::new(SHELL).arg("chrome-extension://ghjemdaipmdebelhbjfjlpkhpdoaefij/").arg("--parent-window=0").env("WISP_HOME", &dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let msg = br#"{"provider":"grok","data":{"weekly":18},"ignored":"secret"}"#;
    let mut input = child.stdin.take().unwrap();
    input.write_all(&(msg.len() as u32).to_le_bytes()).unwrap();
    input.write_all(msg).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"\x0b\0\0\0{\"ok\":true}");
    let file = dir.join("usage/grok.json");
    let data = std::fs::read_to_string(&file).unwrap();
    assert!(!data.contains("secret"));
    assert!(data.contains("18.0"));
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir.join("usage")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn assert_windows_gui(path: &str) {
    let bytes = std::fs::read(path).unwrap();
    let pe = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
    // The subsystem is at offset 68 in both PE32 and PE32+ optional headers.
    let subsystem = pe + 24 + 68;
    assert_eq!(u16::from_le_bytes(bytes[subsystem..subsystem + 2].try_into().unwrap()), 2, "{path}");
}

#[test]
fn gui_entry_points_do_not_require_a_console() {
    assert_windows_gui(SHELL);
    assert_windows_gui(env!("CARGO_BIN_EXE_wisp-standalone"));
}

#[test]
fn version_still_works_with_redirected_output() {
    let output = Command::new(SHELL).arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), format!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION")));
}

#[test]
fn invalid_recovery_arguments_are_rejected() {
    for args in [&["--watch", "0"][..], &["--watch", "invalid"], &["--guard"]] {
        let output = Command::new(SHELL).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn claude_status_line_caches_only_usage_in_an_isolated_profile() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!("wisp-status-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut child = Command::new(SHELL).arg("--wisp-statusline").env("WISP_HOME", &dir).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(br#"{"session_id":"private","rate_limits":{"five_hour":{"used_percentage":23,"resets_at":2000000000}}}"#).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let json = std::fs::read_to_string(dir.join("claude.json")).unwrap();
    assert!(!json.contains("private"));
    assert_eq!(smooth_core::usage::claude(&json, 0).unwrap().windows[0].used, 23.0);
    std::fs::remove_file(dir.join("claude.json")).unwrap();
    std::fs::remove_dir(&dir).unwrap();
}
