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
| tests | **184 passed, 0 failed, 1 ignored** |
| release build | `wisp.exe` (3,611,648 bytes), `wisp-recover.exe` (442,880 bytes) |

Test totals: core unit 107 (was 97 + 10 new for `mode`, `profile`, `recovery`), two core/
platform integration suites 6 + 6, layout suite 28 (+1 ignored, needs game history), store 4,
shell 31, recovery CLI integration 2. Doc-tests 0.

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
  clears record, succeeds with no backup.

## CLI checks run against the release binary with isolated `WISP_HOME`

- `--version` → `Wisp 0.6.0`; `--help` lists the new options.
- `--capabilities` → edition `Core`, `standalone supported: false`, Shell Launcher reason.
- `--standalone` → refusal message on stderr, exit code 3, no changes.
- `--import-from` a temp legacy profile with `theme = "light"` and `clipboard = true` →
  35 fields reported; destination `theme = "light"`, `clipboard = false`,
  `screen_time = false`.
- `wisp-recover --status`, `--diagnose`, `--restore` (with `WISP_TEST=1`) on the isolated
  profile; no real registry values touched.

## Not tested on this machine

- No visible start of `wisp.exe` (`--try` or compatible) and no `--install`/`--uninstall`:
  desktop, taskbar, Explorer, startup and registry were deliberately left untouched.
- `--render` produced `bar`, `home`, `notes`, `start`, `about` previews under
  `docs/screenshots/` with an isolated `WISP_HOME`.
- Standalone mode on Enterprise/Education in a VM was not possible here; only unit tests of
  the gate exist.
