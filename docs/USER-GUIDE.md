# Wisp user guide

## Wisp 0.9.0

Extract the Windows archive and run `wisp.exe --try` for preview mode. Use
`wisp.exe --install` for the per-user install. Check **Start with Windows**
in General after installing. Existing profiles keep their saved bar order.
In **Settings → Bar**, add GPU between Memory and Processor. Click GPU for
the busiest apps or hover for engine and dedicated memory use.

Under **AI limits**, enable Codex to request account limits from the installed
Windows Codex app. Claude Code can supply readings through its status line.
Claude Desktop readings can lag. A clock marks older data. A browser extension
is no longer used. Remove any old Wisp Usage extension from your browser.

## Upgrading from Wisp 0.5.0 (the old profile)

Wisp 0.6.0 is a separate product namespace. It does **not** touch your old profile in
`%LOCALAPPDATA%\Wisp` or the old Install/startup entries. To carry over non-sensitive
preferences on purpose:

```powershell
wisp.exe --import-from "%LOCALAPPDATA%\Wisp"
```

What import copies: general preferences (name, size, clock, week start, language), all
appearance settings, bar settings (edge, island order, screen/panel/hide options, pins,
start pins, hidden apps, icon choices, tray pins), weather units and search options.

What import **never** copies: clipboard history, screen time, GitHub/calendar feeds, AI
accounts and sources, alert codes/screenshots/mutes, notifications, notes, stash, todos,
events, timers, login codes or secrets. Those start off/empty in the new profile.

The import backs up an existing `%LOCALAPPDATA%\WispDesktop\config.toml` as
`config.toml.backup-<seconds>` first, refuses a malformed source file, and refuses to import
a folder into itself. `--import-from` needs a folder path after it.

## Data locations

| Item | Wisp 0.6.0 | Old Wisp 0.5.0 (untouched) |
| --- | --- | --- |
| Data folder | `%LOCALAPPDATA%\WispDesktop` (`WISP_HOME` overrides) | `%LOCALAPPDATA%\Wisp` |
| Startup value | `Run\WispDesktop` | `Run\Wisp` |
| Uninstall key | `Uninstall\WispDesktop` | `Uninstall\Wisp` |
| Programs folder | `%LOCALAPPDATA%\Programs\WispDesktop` | `Programs\Wisp` |
| Shortcut | `Wisp Desktop.lnk` | `Wisp.lnk` |
| Claude status-line flag | `--wisp-statusline` | `--claude-statusline` |

Uninstalling Wisp 0.6.0 removes only WispDesktop entries and the WispDesktop profile (and
asks before deleting settings). It never deletes the old Wisp folder or registry entries.

## Operating modes

- `--try`: preview beside the taskbar. Nothing is hidden, no keys are claimed, no recovery
  record is written, nothing persistent changes.
- default: compatible mode. Floating bar beside Explorer; writes a recovery record before
  any takeover and a taskbar note before hiding Explorer's taskbar.
- `--standalone`: describes the standalone gate. Refused on Windows 11 Home (`Core`); on
  supported editions it explains that standalone is not enabled in this build. It never
  changes the system.
- `--capabilities`: prints the mode table for this PC and edition.

## Recovery

`wisp-recover.exe` works from Task Manager (File > Run new task) or a terminal, without the
bar or a valid config:

| Option | Effect |
| --- | --- |
| `--status` | Profile folder, edition, legacy profile presence, config presence, record state, taskbar note. |
| `--restore` | Restores the Windows taskbar and clears WispDesktop's startup values. Idempotent and safe to repeat. |
| `--reset-config` | Moves a damaged `config.toml` to `config.toml.damaged-<seconds>`, restores the newest import backup if any, optionally falls back to defaults, clears the recovery record. |
| `--diagnose` | Sanitized diagnostic lines (no titles, notification text, clipboard or screenshots). |
| `--capabilities` | Same capability table as `wisp --capabilities`. |

More detail in [RECOVERY.md](RECOVERY.md).

## Everyday commands

| Command | Effect |
| --- | --- |
| `wisp.exe` | Start, or open settings of the running copy. |
| `wisp.exe --quit` | End the running copy; restores the taskbar. |
| `wisp.exe --restore` | Bring the Windows taskbar back at once. |
| `wisp.exe --install` | Copy to `Programs\WispDesktop`, shortcut `Wisp Desktop.lnk`, per-user Installed apps entry. |
| `wisp.exe --uninstall` | Remove WispDesktop entries and program copy; asks before deleting settings. |
| `wisp.exe --version` | Prints `Wisp 0.9.0`. |
| `wisp.exe --help` | Lists options. |

## Privacy defaults

Clipboard history, screen time, GitHub/calendar feeds, Codex and T3 queries, notifications, alert codes
and screenshots all default to off. Update checks are disabled; the About page shows
"Local build: update checks are off until a release feed exists". See [PRIVACY.md](PRIVACY.md).
