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
