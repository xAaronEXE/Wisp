# Wisp testing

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
| release build | `wisp.exe` (3,691,008 bytes), `wisp-recover.exe` (562,688 bytes), `wisp-standalone.exe` (365,568 bytes) |

Test totals (0.7.0): core unit 117, platform 6, core integration 6, layout suite 31 (+1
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

- `--version` → `Wisp 0.6.0`; `--help` lists the new options.
- `--capabilities` → edition `Core`, `standalone supported: false`, Shell Launcher reason.
- `--standalone` → refusal message on stderr, exit code 3, no changes.
- `--import-from` a temp legacy profile with `theme = "light"` and `clipboard = true` →
  35 fields reported; destination `theme = "light"`, `clipboard = false`,
  `screen_time = false`.
- `wisp-recover --status`, `--diagnose`, `--restore` (with `WISP_TEST=1`) on the isolated
  profile; no real registry values touched.
- `wisp.exe --version` → `Wisp 0.7.0`; `--standalone-status`, `--standalone` (exit 3),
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
