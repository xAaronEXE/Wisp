# Wisp standalone shell — status and design

## Honest summary

Version 0.8.0 implements the standalone shell phases that were missing: a guarded standalone
desktop layer, a Shell Launcher wrapper and registration path, recovery removal of the
registration, SID-based recovery validation, and a VM validation harness. **The feature is
still disabled on this PC** because Windows 11 Home cannot use Shell Launcher, and because
no Enterprise/Education VM validation has been recorded for this build. Nothing in this
session registered Shell Launcher, started a standalone session, or changed the host
desktop.

The edition gate and every recovery safeguard from 0.6.0 remain in force.

## Edition gate

Microsoft Shell Launcher is only supported on Enterprise, Education and IoT Enterprise
editions. Windows 11 Home (`EditionID Core`) and Pro cannot use it. Wisp reads `EditionID`
from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.

- Home / Pro / unknown: `wisp --standalone`, `--standalone-enable`, `--standalone-session`
  and `wisp-standalone.exe` refuse with a reason and exit code 3 before any change.
- Enterprise / Education / IoT Enterprise: the edition gate passes, but enabling also needs
  all of these: an elevated process, Windows not in Safe Mode, a passing
  `standalone-validation.json` whose edition matches, explicit `--standalone-enable --yes`,
  and a successful `WESL_UserSetting` registration. Without a passing validation record the
  command is refused.

## What this build implements

### Phase 2 — standalone shell process

- `wisp-standalone.exe` is the launcher registered with Shell Launcher. It checks the gates,
  sets the launcher proof marker (`WISP_STANDALONE_SESSION=1`) and starts
  `wisp.exe --standalone-session` next to it. If it refuses (Safe Mode, missing consent,
  unsupported edition, repeated failures), it turns registration and consent off and starts
  Explorer if needed.
- `wisp.exe --standalone-session` re-checks edition, consent, validation, registration and
  Safe Mode, writes the recovery record with mode `standalone` **before** creating any
  window, and runs the shell with `Run { standalone: true }`.
- The shell bar runs as the always-present shell bar (`bar.hide` forced to `Never`, no strip
  reservation, no Explorer taskbar hiding). Wisp becomes the notification-area host
  (`Shell_TrayWnd`) when Explorer is absent, and takes the configured key hooks (Win,
  Alt+Tab, media keys).
- A desktop layer window (`crates/shell/src/desktop.rs`, class
  `WispDesktopShellDesktop`) sits behind normal windows at the bottom of the z-order. It
  paints the wallpaper (blurred copy from the background loader, or an accent gradient), a
  grid of items scanned from the user and Public Desktop folders, and opens an item on
  double click. A right click on an item opens a menu with Open, Rename and Delete. Rename
  shows a small text box on the desktop layer; Delete asks for confirmation and then moves
  the item to the Recycle Bin. It exists only in standalone sessions.
- The existing Start/search/panels/window switching/tray UI is the same tested bar code.
- `--render desktop out.png` paints this desktop layer offscreen without starting a session;
  see `docs/screenshots/standalone-desktop.png`.

### Phase 3 — Shell Launcher registration

- `platform::shellreg` uses the documented `WESL_UserSetting` WMI class in
  `root\standardcimv2\embedded` through Windows PowerShell:
  `SetShell(sid, exe, 0)` and `SetEnabled($true)` to enable; `SetShell(sid, '', 0)`,
  `RemoveCustomShell(sid)`, `SetEnabled($false)` to disable. It never edits `winlogon\Shell`
  or Explorer policies.
- `wisp --standalone-enable --yes` checks every gate, requires the wrapper binary, copies
  both binaries to `%LOCALAPPDATA%\Programs\WispDesktop`, writes `standalone.json` consent,
  then calls Shell Launcher. On failure it reverts consent to off.
- `wisp --standalone-disable` removes the registration and clears consent, then starts
  Explorer if it is not running.
- `wisp --standalone-status` prints edition, consent, validation, Safe Mode, elevation,
  registration state and the registration gates without changing anything.
- `wisp-recover --restore` now calls `shellreg::disable_for_recovery()` through its rollback
  plan (`RemoveShellRegistration`), works from Safe Mode or an elevated terminal, and
  clears consent. On Home it reports that nothing is registered.
- `--install` copies `wisp-standalone.exe` beside `wisp.exe`; `--uninstall` removes both.

### Phase 4 — validation harness

- `scripts/standalone-vm-check.ps1` runs in a disposable Enterprise/Education/IoT Enterprise
  VM from an elevated prompt, in the folder with `wisp.exe`, `wisp-standalone.exe` and
  `wisp-recover.exe` (or with `-BinDir`). It refuses unsupported editions and non-elevated
  shells.
- A clean VM has no validation record, and `--standalone-enable` needs one. So the harness
  first writes a temporary `standalone-validation.json` (`temporary: true`, empty `checks`)
  and saves its progress in `standalone-vm-progress.json`. It then runs
  `wisp --standalone-enable --yes`. The gates are unchanged: enable still needs an elevated
  shell, Safe Mode off, a supported edition and a matching record.
- The script asks for a sign-out and sign-in, then resumes and walks through the nine manual
  checks (clean sign-in, desktop items, tray/notifications, lock/sleep, multi-user, crash
  circuit breaker, Safe Mode recovery, servicing, rollback). Each confirmation is saved at
  once. Checks that need a sign-out, Safe Mode or a reboot can be answered `s` (later); run
  the script again to continue.
- Only after all nine checks are confirmed does it replace the temporary record with the
  final `standalone-validation.json` (all check names, no `temporary` flag). If a check fails,
  or you stop the run with `-Abort`, the script runs `wisp --standalone-disable` (then
  `wisp-recover --restore` if needed), removes the temporary record, restores any earlier
  record and clears the progress. No validation record is kept.
- JSON is written as UTF-8 without a byte order mark. `load_json` also accepts a byte order
  mark, for records written by older Windows PowerShell.
- **Not run here:** this host is Windows 11 Home, and a VM with a supported edition was not
  available. There is no validation record on this PC, so enabling stays blocked even if the
  edition check were bypassed.

## Safeguards

- `standalone.json` consent is tied to the edition; changing edition invalidates it.
- `standalone-validation.json` must say `passed: true`, have a date and host, and match the
  current edition. The validation harness writes a temporary record only for its own run and
  keeps a final passing record only after all nine checks are confirmed.
- Safe Mode always blocks registration and session start.
- Session start requires the wrapper proof marker, enabled registration, consent and fewer
  than 3 consecutive unclean starts. At the limit (or on missing consent, Safe Mode or an
  unsupported edition) the wrapper turns consent off and starts Explorer. It removes Shell
  Launcher only when it has administrator rights; otherwise run `wisp-recover --restore`
  from an elevated prompt to remove the registration. Errors are written to
  `%LOCALAPPDATA%\WispDesktop\standalone-error.txt`.
- Recovery record schema 2 includes the Windows user SID; records from another product,
  user, SID, session or unknown schema are rejected.
- Preview runs write no recovery record. Compatible runs write a `compatible` record;
  standalone runs write a `standalone` record. Only standalone runs create the desktop
  window.
- Recovery actions are bounded and repeatable; `wisp-recover --restore` works without the
  bar, GPU, network or a valid config.

## Known gaps (not done in this build)

- Desktop file operations are intentionally small:
  - Only direct children of the user Desktop and Public Desktop folders can be renamed or
    deleted. Items inside folders, drives, Desktop folder roots and paths outside those
    folders are refused.
  - Rename stops on an existing name (except a case-only change). Names with `\ / : * ? " < > |`,
    control characters, trailing dots or spaces, `desktop.ini`, DOS device names (`CON`, `NUL`,
    `COM1`..., `LPT1`...) and names over 255 characters are refused; leading and trailing
    spaces are trimmed before the check.
  - Rename keeps the item in the same folder and uses the normal file-system rename. It does
    not change shortcuts, file contents, icon cache or Explorer's icon positions, and it is
    not logged; there is no undo inside Wisp (use Explorer or the Recycle Bin).
  - Rename accepts one character at a time from the active keyboard layout through the
    window message queue. It accepts BMP characters; surrogate pairs (many emoji) are not
    composed. IME composition and clipboard paste are not supported.
  - Delete uses the Windows Recycle Bin (`SHFileOperationW` with undo allowed). Wisp shows
    one confirmation dialog and no second Windows prompt; a Recycle Bin policy that removes
    items at once applies as configured in Windows. Folders are sent to the Recycle Bin with
    their contents; there is no permanent-delete option and no progress bar for large folders.
  - No multi-select, rubber-band select, drag and drop, copy/cut/paste, new file or folder,
    shortcut editing, properties dialog, sort options or keyboard navigation of icons. Only
    one operation runs at a time, and a new scan replaces any open menu or dialog.
  - The grid is fixed to the first monitor; icons do not keep Explorer's positions or sort
    order.
  - The layer scans the Desktop folders at start, after each rename or delete, and when the
    desktop is clicked. A new file created by another program appears at the next click or
    after a file operation, not by a background watch.
  - Paint and pointer input use one scale: the window's own DPI. The client area in physical
    pixels is converted to DIPs once for layout, painting and hit tests, so clicks match
    painted items at any display scale. When the monitor layout, resolution or scale changes,
    or the graphics device is reset, the app closes the old desktop window before it builds
    the new one. Cells that do not fit to the right of the first screen are clipped.
- Desktop layer: no drag-and-drop onto the desktop, no per-monitor desktops or icon
  positions, no real wallpaper file image when the background loader has not produced one
  (accent gradient is shown instead).
- No task switcher separate from the existing bar UI and no custom shell-level file manager;
  files open in the normal associated programs, folders open in Explorer's window when
  Explorer is not the shell (which may open a folder window without a taskbar).
- Lock/suspend/resume and multi-user behavior rely on normal Windows session handling; Wisp
  adds no separate session code for them. They are manual VM checks.
- No SID-to-user lowering of policy; Shell Launcher policies are per SID by Windows design.
- No automatic update feed; updates stay off.

## Why Home cannot run it

Home has no Shell Launcher feature. Alternatives such as replacing the `Shell` registry
value or Explorer policies are unsupported, break servicing and can leave a machine without
a desktop. Wisp will not use them. On Home, use WispLite or Wisp in compatible mode.
