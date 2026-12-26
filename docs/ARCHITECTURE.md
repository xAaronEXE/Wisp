# Wisp architecture

Wisp shares the Smooth crate split with WispLite:

- `smooth-shapes` — colour, geometry, primitives.
- `smooth-core` — pure logic: config, layout, edits, store, search, release, i18n.
  Product identity: `APP = "Wisp"`, `APP_ID = "WispDesktop"`, `HOME_VAR = "WISP_HOME"`.
  Product modules:
  - `mode` — modes, stages, permissions, edition gate, transition checks.
  - `profile` — legacy profile detection, allow-listed import, destination backup.
  - `recovery` — versioned record, validation, rollback plan, attempt counting.
- `smooth-platform` — Windows wrappers; `util::data_dir()` resolves
  `%LOCALAPPDATA%\WispDesktop` or `WISP_HOME`; `util::edition_id()` and
  `util::session_id()` feed the gates and recovery record.
- `smooth-compose` — rendering back end.
- `smooth-shell` — the bar, panels, settings, installer, updater, guard, render harness.
  - `main.rs` parses modes and options; for non-preview runs it calls `begin_record` before
    `taskbar::give_back` and `guard::start`, and `end_record` on clean exit.
  - `bin/wisp-recover.rs` is the independent recovery console.
  - `tests/recovery_cli.rs` drives the recovery binary in an isolated `WISP_HOME`.

## Namespace isolation

Everything that persists or is registered uses `WispDesktop` instead of `Wisp`: data folder,
Run value, Uninstall key, StartupApproved value, Programs folder, shortcut name, window
classes (`WispDesktopShell`, `WispDesktopShellHost`, `WispDesktopShellCall`), guard mutex
`Local\WispDesktopShell-`, Claude flag `--wisp-statusline`, settings backup
`settings.json.before-wispdesktop`. Visible text stays `Wisp`, `Wisp Desktop.lnk` is the
only visible desktop name difference. WispLite and Wisp use distinct names, so both can be
installed side by side; the old Wisp 0.5.0 install is left alone.

## Startup and shutdown

1. Parse options; `--import-from`, `--capabilities`, `--standalone`, `--version`, `--help`
   print and exit without touching the desktop. `--standalone` exits 3 on Home or when not
   enabled.
2. For a normal run, wait until no other copy owns the guard mutex (`guard::alone`).
3. Write the recovery record (non-preview only).
4. Restore any leftover taskbar note, start the guard process.
5. Run the app (`app::start`), wrapped in panic capture that writes `crash.txt`.
6. On clean exit mark the record ready; on error/panic restore the taskbar and leave the
   record not ready so the next start and `wisp-recover` see it.

## Installer

`--install` copies to `Programs\WispDesktop`, shortcut `Wisp Desktop.lnk`, per-user entries
under `Uninstall\WispDesktop`. `--uninstall` restores the taskbar, removes only WispDesktop
registry values, the shortcut and the WispDesktop program copy, removes the Claude hook only
if it points at this exe with `--wisp-statusline`, and deletes `%LOCALAPPDATA%\WispDesktop`
only when `WISP_HOME` is unset and the user confirms. The legacy `%LOCALAPPDATA%\Wisp`
folder is never touched.

## Updating

Present but inert: `release::FEED_READY = false`, `update::look` returns "nothing" without
network access, `app::look_for_update` returns immediately, Settings/About hides the update
controls and shows the local-build note. `REPO` is `xAaronEXE/Wisp` so when a private feed is
ever established the parser and tests already restrict URLs to that repository.
