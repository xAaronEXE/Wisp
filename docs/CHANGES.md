# Wisp changes from the reconstructed baseline

- Version `0.6.0`; visible name stays `Wisp`, binaries `wisp.exe` and `wisp-recover.exe`.
- Internal namespace moved to `WispDesktop` to protect the old 0.5.0 profile and install:
  data `%LOCALAPPDATA%\WispDesktop`, `APP_ID`, `HOME_VAR` (`WISP_HOME`), Run/StartupApproved
  value, `Uninstall\WispDesktop`, `Programs\WispDesktop`, `Wisp Desktop.lnk`,
  `WispDesktopShell*` classes, guard mutex `Local\WispDesktopShell-`, flag
  `--wisp-statusline`, backup `settings.json.before-wispdesktop`.
- New core modules `mode`, `profile`, `recovery`, with unit tests.
- New CLI options: `--import-from DIR`, `--standalone`, `--capabilities`; recovery record
  written/updated around non-preview runs.
- New binary `wisp-recover` (`--status`, `--restore`, `--reset-config`, `--diagnose`,
  `--capabilities`, `--help`) and its integration tests.
- Release: `REPO = "xAaronEXE/Wisp"`, `FEED_READY = false`; About page shows local-build
  note and hides update controls; `update::look` and `app::look_for_update` stop without
  network access.
- New icon `crates/shell/res/wisp.ico` used by `build.rs`.
- GitHub workflows disabled (`*.yml.disabled`).
- `Config` `Feeds` uses derived `Default`; clippy clean with `-D warnings`.
- Documentation and rendered previews under `docs/`.

## 0.7.0 — standalone shell phases

- Core `standalone` module: consent and validation records, registration/session gates
  (edition, Safe Mode, elevation, validation match, consent, launcher proof, repeated
  failures), desktop item scan, grid and hit test, session event mapping.
- Recovery record schema 2 with Windows user SID validation; rollback plan adds
  `RemoveShellRegistration`.
- Platform `shellreg`: `user_sid`, `safe_boot`, `elevated`, `explorer_running`,
  `start_explorer`, WMI status and enable/disable through `WESL_UserSetting`.
- Shell: `--standalone-status`, `--standalone-enable --yes`, `--standalone-disable`,
  `--standalone-session`; new `wisp-standalone.exe` launcher with failure circuit breaker
  and rollback; standalone desktop layer window and `--render desktop` preview; standalone
  bar mode (never hides, becomes tray host, no work-area strip).
- `wisp-recover --restore` removes Shell Launcher registration when present; `--reset-config`
  clears consent; `--status`/`--diagnose` show standalone state.
- `--install`/`--uninstall` handle `wisp-standalone.exe`; VM validation script
  `scripts/standalone-vm-check.ps1`; docs and desktop preview updated.
- Version 0.7.0; tests 195 passed, 1 ignored.
