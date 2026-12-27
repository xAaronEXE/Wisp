# Wisp testing

## Startup and game-mode regression checks

The reviewed source passed 221 Rust tests on Windows with game history available.
The stacked display regression checks the reserved edge with negative coordinates.
The opt-in installed Codex test makes two read-only quota requests using the signed-in Windows app.
GPU tests cover per-engine aggregation and ranking by application.
Claude Desktop tests cover sample ordering, missing data after account changes,
zero and invalid percentages, and separate five-hour and weekly expiry.
Run the optional game-history test only on a host with a populated Windows game list.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline -- --include-ignored
cargo build --workspace --release --locked --offline
```

The glass themes have tests for contrast, tint and settings persistence. Preview the controls with
`wisp.exe --render settings-look glass.png midnight`.

Regression coverage includes the GUI executable header, redirected version output,
invalid recovery arguments, exact startup target matching, both Windows keys,
game shortcut pass-through and a single pill-height reservation on either edge.

For release acceptance on a disposable Windows profile, check these cases.

1. Run preview. Verify the taskbar and startup settings stay unchanged.
2. Run normally from a permanent folder. With taskbar replacement enabled and
   hiding set to Never, verify a 46-pixel reservation at 100% scale and normal size.
3. Enable Start with Windows. Sign out and back in and verify a single shell
   with one recovery child and no console. Disable startup in Task Manager.
   Check that running the installer leaves the Windows decision intact.
4. In a full-screen game, tap either Windows key to toggle Start. Check Win+E,
   Alt+Tab and volume pass through. Disable the Windows-key setting and retest.
5. Quit the shell and verify Explorer returns and the helper exits. Test an
   unexpected app exit separately. The helper should restore the taskbar and exit.
6. Check Defender Protection History after each test. Stop on a detection and
   retain the event details for review. A clean file scan alone cannot verify
   sign-in behavior.

## Earlier release results

Environment: Windows 11 Home (EditionID `Core`), build 26300.10253, Rust 1.100.1 MSVC,
offline cargo cache (`--locked`).

## Commands run

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
cargo build --release --locked
```

## Results

| Check | Result |
| --- | --- |
| fmt | clean |
| clippy `-D warnings` (all targets) | clean |
| tests | **202 passed, 0 failed, 1 ignored** |
| release build | `wisp.exe` (3,713,024 bytes), `wisp-recover.exe` (562,176 bytes), `wisp-standalone.exe` (369,664 bytes) |

Test totals (0.8.0): core unit 117, platform 6, core integration 6, layout suite 31 (+1
ignored, needs game history), store 4, shell 35, recovery/standalone CLI integration 3.
Doc-tests 0.

New tests cover:

- `mode`: Home/Core refused, Enterprise/Education allowed; explicit per-state permissions;
  rejected incompatible transitions and simultaneous modes.
- `profile`: allow-list import only, private fields stay at defaults, destination backup,
  malformed source rejected, same-folder import refused, legacy profile detected only.
- `recovery`: product/owner/session/schema validation, bounded repeatable rollback plan,
  attempt counting (clean vs unclean, other-user records ignored), round trip and future
  schema rejection.
- `recovery_cli`: status/diagnose/capabilities without profile, unknown option exit 2,
  repeatable `--restore`, `--reset-config` keeps `.damaged` copy and restores newest backup,
  clears record, succeeds with no backup; a second test drives `wisp.exe` (`--standalone-status`
  shows blocked gates, `--standalone`, `--standalone-enable --yes` and
  `--standalone-session` exit 3 on Home, a refused enable writes no consent,
  `--standalone-disable` turns consent off, `--help` lists new options).
- `standalone` core: registration/session gates, consent and validation round trip
  (including a record with a UTF-8 byte order mark), desktop scan/sort/dedupe, item name
  rules, rename and delete checks on temp folders.
- Desktop layer unit tests (no window): scale sanitising, paint cells against physical
  clicks at 100–300% scale and several resolutions, menu/confirmation/rename hit areas,
  and keeping a newer view when an old view closes.
- `shellreg` platform: SID format, `WESL_UserSetting` scripts with quote escaping, status
  parsing, Safe Mode false on the test host.

## CLI checks run against the release binary with isolated `WISP_HOME`

- `--version` → `Wisp 0.8.0`; `--help` lists the new options.
- `--capabilities` → edition `Core`, `standalone supported: false`, Shell Launcher reason.
- `--standalone` → refusal message on stderr, exit code 3, no changes.
- `--import-from` a temp legacy profile with `theme = "light"` and `clipboard = true` →
  35 fields reported; destination `theme = "light"`, `clipboard = false`,
  `screen_time = false`.
- `wisp-recover --status`, `--diagnose`, `--restore` (with `WISP_TEST=1`) on the isolated
  profile; no real registry values touched.
- `wisp.exe --version` → `Wisp 0.8.0`; `--standalone-status`, `--standalone` (exit 3),
  `--render desktop` on isolated profiles (`docs/screenshots/standalone-desktop.png`).
- `wisp-standalone.exe` was built and packaged but never launched.
- Desktop file operations: core tests cover name rules, rename and delete checks on temp
  folders only. The live right-click menu, rename box, confirmation dialog and Recycle Bin
  move were compiled and rendered but not clicked through in a standalone session.

## Not tested on this machine

- No visible start of `wisp.exe` (`--try` or compatible) and no `--install`/`--uninstall`:
  desktop, taskbar, Explorer, startup and registry were deliberately left untouched.
- `--render` produced `bar`, `home`, `notes`, `start`, `about` previews under
  `docs/screenshots/` with an isolated `WISP_HOME`.
- Standalone mode on Enterprise/Education in a VM was not possible here; the VM validation
  script was not run and no validation record exists. Shell Launcher registration/removal,
  the desktop layer window, tray-host takeover and sign-in as Wisp were not executed.
- `scripts/standalone-vm-check.ps1` passes the Windows PowerShell 5.1 parser check. It was
  not run end to end: this host is Windows 11 Home, and the script refuses unsupported
  editions. The temporary record, resume, `-Abort` cleanup and final record write are
  therefore designed and parsed, not observed on an Enterprise/Education VM.
