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

## Unreleased — validation flow fix

- `scripts/standalone-vm-check.ps1` now works on a clean VM. Because `--standalone-enable`
  needs a validation record, the harness writes a temporary record (`temporary: true`, no
  checks), enables standalone, and saves confirmation after each of the nine checks. It can
  resume across sign-out, Safe Mode and reboot (`s` = later). Only after all checks pass does
  it write the final validation record. A failed or aborted run (`-Abort`) turns standalone
  off, removes the temporary record and restores any earlier record. JSON is written without
  a byte order mark.
- Core `standalone::load_json` accepts a UTF-8 byte order mark, so records written by older
  Windows PowerShell scripts still load. Unit test added.

## Unreleased — standalone desktop file operations

- Core `standalone`: validated item rename (`clean_name`, `rename_item`) and delete check
  (`check_delete`) limited to direct children of the given Desktop folders; engine-side
  tests cover bad names, reserved names, collisions, outside paths, nested items and roots.
- Platform `files::trash`: sends one file or folder to the Recycle Bin through
  `SHFileOperationW` with undo allowed and no extra prompt.
- Standalone desktop layer: right-click menu (Open, Rename, Delete), in-window rename box
  with error text, and a modal delete confirmation. The layer repaints itself after each
  action and rescans the Desktop folders. See `docs/STANDALONE.md` for limits.
- Standalone review fixes: the guard no longer relaunches a crashed standalone shell as
  compatible Wisp; `wisp-recover --restore` removes Shell Launcher even without a recovery
  record; `--reset-config` also turns standalone registration off; Shell Launcher disable
  checks the resulting state before it reports success; a failed enable removes a partial
  registration; the launcher writes errors to `standalone-error.txt` and states when it
  could not remove registration without administrator rights; the desktop window stays at
  the bottom after clicks and rescans Desktop folders when clicked; an error while first
  painting the desktop closes its window.
- Removed unused core standalone helpers: session event mapping and grid/hit-test helpers.
- Desktop layer hardening: one DPI and client-size layout drives paint and pointer hit tests;
  the desktop window is hidden until its first paint succeeds and is closed on any creation
  error; closing an old window never clears a newer active view; the app closes the desktop
  before rebuilding it on monitor changes and recreates it after a graphics device reset;
  the desktop window ignores DPI/display resize messages and waits for the app rebuild;
  added four unit tests for scale layout, cell clicks, menu/dialog clicks and view teardown.
- Note: these changes were made after the 0.7.0 package and GitHub push. The package and the
  private repo do not include them yet.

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
- Version 0.7.0; tests 195 passed, 1 ignored (now 201 after desktop operations, removal of unused helpers and desktop layer tests).
