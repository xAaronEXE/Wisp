# Wisp

**Wisp** is an attempt at a full desktop shell for Windows 11, split out of the older
Smooth-based bar so it can evolve separately from the Explorer companion **WispLite**.

Wisp is free software under the **GNU General Public License version 3 only** (`GPL-3.0-only`).
No telemetry, no accounts, no ads, no update nagging: `release::FEED_READY` is `false`, the
About page hides fetch controls, and no release feed exists. Wisp is an independent project,
not connected with Microsoft. It is derived from [Smooth](https://github.com/fursonek/smooth)
(GPL-3.0); the baseline was reconstructed and is documented in
[docs/RECONSTRUCTION.md](docs/RECONSTRUCTION.md).

![Wisp bar](docs/screenshots/bar.png)

## Appearance

Open **Settings → Look** and choose Midnight (blue-gray), Graphite (neutral) or
Tide (teal). Choose Live for a blurred desktop backdrop. Tint controls how much
of that backdrop shows through. Dark, Light and Like Windows still support custom accents.
The Start button, Windows shortcut and app panels share the flowing W symbol.

## Claude usage

Wisp checks Claude Desktop's local `plan-usage-history.json` once a minute
while the AI limits pill is enabled. The newest available reading wins when
Claude Code also reports limits. Desktop samples can lag behind the service.
See **Settings → AI limits → Claude Desktop** for the sample age. Wisp drops
five-hour and weekly readings after five hours and seven days respectively.
Desktop history does not include exact reset times.

Connect the Claude Code status line under **Settings → AI limits**. In Names mode,
**Claude —** means the link is configured but neither source has supplied a current
limit. Wisp stores only the usage percentages and reset times from the session and
weekly windows. It does not read Claude credentials. If you move Wisp, use Connect
again to point the status line to the current executable.

## Startup, games and bar height

Run `wisp.exe` directly from a permanent folder. Enable **Start with Windows** in
Settings to start it at sign-in. Keep only one of Wisp and WispLite enabled at a time
so they don't compete for the same keys and taskbar. Preview mode leaves Windows in control.

With **Replace the taskbar** on and hiding set to **Never**, the default reservation
for maximized windows is one pill high plus the edge margin (54 logical pixels at normal
size).
In a full-screen game, **Step aside for games** hides the bar. If **Windows key** is
enabled, tapping either Windows key opens Wisp Start. Win shortcuts, Alt+Tab and
media keys pass through during game mode.

The startup toggle applies to this exact executable. After moving or installing a new copy,
check the toggle again. Windows Startup Apps settings take precedence. A recovery helper
restores the taskbar after an unexpected exit. It never restarts the app.

## Current state (version 0.8.0)

Wisp now has the guarded pieces of a standalone shell: desktop layer, Shell Launcher
launcher/registration, recovery and a VM validation harness. **It is not enabled on Windows
11 Home** (no Shell Launcher there) and stays blocked until a disposable Enterprise/Education
VM validation record exists. On Home it runs only as a compatible bar or preview. What is
real in this build:

- The full compatible desktop-shell UI from the shared bar code base: bar, panels, start and
  search, home panel, notifications, settings, privacy switches, update plumbing disabled.
- **Protected profile and install namespace**: data lives in `%LOCALAPPDATA%\WispDesktop`
  (portable override `WISP_HOME`); uninstall key `Uninstall\WispDesktop`; programs folder
  `Programs\WispDesktop`; shortcut `Wisp Desktop.lnk`; window classes `WispDesktopShell*`;
  guard mutex `Local\WispDesktopShell-`; startup value `WispDesktop`. It never uses, edits or
  deletes the older `%LOCALAPPDATA%\Wisp` profile or old registry entries.
- **Explicit preference import**: `wisp --import-from <dir>` copies only allow-listed
  non-sensitive fields (look, bar order and pins, general preferences, search/weather units)
  into the new profile, after backing up the destination. It never imports clipboard history,
  screen time, notes, notifications, AI accounts or secrets. See
  [docs/USER-GUIDE.md](docs/USER-GUIDE.md).
- **Mode and capability model** (`smooth_core::mode`): preview, compatible and standalone
  modes, each startup stage with explicit permissions and rejected incompatible transitions.
  The edition gate refuses standalone on Windows 11 Home / `Core`. See
  [docs/CAPABILITY-MATRIX.md](docs/CAPABILITY-MATRIX.md).
- **Standalone phases 2–4** (`smooth_core::standalone`, `platform::shellreg`,
  `wisp-standalone.exe`, desktop layer window): consent + VM validation gates, Shell
  Launcher registration through `WESL_UserSetting`, recovery removal, SID-checked record.
  `--standalone-enable --yes` needs supported edition, admin, Safe Mode off and a matching
  validation record; today it is refused without a VM validation. Standalone desktop item
  actions: Open, Rename and Delete (Recycle Bin). See [docs/STANDALONE.md](docs/STANDALONE.md).
- **Recovery record and tool**: a versioned local record (`recovery.json`) with owner and
  session validation and a rollback plan, plus the keyboard-usable `wisp-recover.exe`
  (`--status`, `--restore`, `--reset-config`, `--diagnose`, `--capabilities`). See
  [docs/RECOVERY.md](docs/RECOVERY.md).
- No telemetry, accounts, ads or update feed. Private features are off by default.

Not done yet: drag-and-drop, copy/cut/paste, new file or folder, icon positions and
per-monitor desktops, and real sign-in validation in a supported VM.
See [docs/STANDALONE.md](docs/STANDALONE.md) for the exact gaps.

| Command | Meaning |
| --- | --- |
| `wisp.exe --try` | Preview beside the taskbar; nothing persistent changes. |
| `wisp.exe` | Compatible mode. |
| `wisp.exe --import-from DIR` | Explicit import of non-sensitive preferences. |
| `wisp.exe --capabilities` | Capability table for this PC's edition. |
| `wisp.exe --standalone` | Checks readiness; refuses with a reason and exit 3 when blocked. |
| `wisp.exe --standalone-status` | Prints consent, validation, Safe Mode, elevation, registration and gates. |
| `wisp.exe --standalone-enable --yes` | Registers Shell Launcher for this user when every gate passes. |
| `wisp.exe --standalone-disable` | Removes Shell Launcher registration and clears consent. |
| `wisp.exe --restore` / `--quit` | Restore the taskbar / end the running copy. |
| `wisp.exe --install` / `--uninstall` | Per-user install/remove under the WispDesktop names. |
| `wisp-recover.exe --status` / `--restore` / `--reset-config` / `--diagnose` | Recovery without the bar. |

## Build and test

Requirements: Windows 11 x64, Rust 1.100.1 MSVC, offline cargo cache for `--locked`.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
cargo build --release --locked
```

Binaries: `target/release/wisp.exe`, `target/release/wisp-recover.exe`,
`target/release/wisp-standalone.exe`. Tests: **216 passed**, including the optional game-history test. Details
in [docs/TESTING.md](docs/TESTING.md).

## Documentation

- [STATUS.md](docs/STATUS.md) — what is done, tested, not tested, blocked.
- [USER-GUIDE.md](docs/USER-GUIDE.md) — commands, profiles, import, recovery.
- [CAPABILITY-MATRIX.md](docs/CAPABILITY-MATRIX.md) — modes, editions, what Windows keeps.
- [STANDALONE.md](docs/STANDALONE.md) — design, edition gate, readiness gaps.
- [RECOVERY.md](docs/RECOVERY.md) — record schema, validation, rollback, safe mode.
- [ARCHITECTURE.md](docs/ARCHITECTURE.md), [PRIVACY.md](docs/PRIVACY.md),
  [TESTING.md](docs/TESTING.md), [RECONSTRUCTION.md](docs/RECONSTRUCTION.md),
  [CHANGES.md](docs/CHANGES.md).

## License

GPL-3.0-only. See [LICENSE](LICENSE).
