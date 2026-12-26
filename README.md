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

## Current state (version 0.6.0)

Wisp **does not yet replace the Windows desktop**. What is real in this build:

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
  The edition gate refuses standalone on Windows 11 Home / `Core`; on Enterprise/Education it
  reports "not enabled in this build". See [docs/CAPABILITY-MATRIX.md](docs/CAPABILITY-MATRIX.md).
- **Recovery record and tool**: a versioned local record (`recovery.json`) with owner and
  session validation and a rollback plan, plus the keyboard-usable `wisp-recover.exe`
  (`--status`, `--restore`, `--reset-config`, `--diagnose`, `--capabilities`). See
  [docs/RECOVERY.md](docs/RECOVERY.md).
- No telemetry, accounts, ads or update feed. Private features are off by default.

Not implemented yet: the standalone shell itself (file manager, taskbar replacement, shell
registration and sign-in integration). See [docs/STANDALONE.md](docs/STANDALONE.md).

| Command | Meaning |
| --- | --- |
| `wisp.exe --try` | Preview beside the taskbar; nothing persistent changes. |
| `wisp.exe` | Compatible mode. |
| `wisp.exe --import-from DIR` | Explicit import of non-sensitive preferences. |
| `wisp.exe --capabilities` | Capability table for this PC's edition. |
| `wisp.exe --standalone` | Refuses with an explanation on Home; not enabled elsewhere. |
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

Binaries: `target/release/wisp.exe`, `target/release/wisp-recover.exe`. Tests: **184 passed,
0 failed, 1 ignored**. Details in [docs/TESTING.md](docs/TESTING.md).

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
