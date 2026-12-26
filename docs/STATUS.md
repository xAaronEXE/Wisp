# Wisp status

Version: **0.6.0** · Date: 2026-12-26 · Target: Windows 11 x64 · Host tested: Windows 11
Home (`EditionID Core`), build 26300.10253

## Done and checked

- Independent product namespace `WispDesktop` everywhere outside visible text: data
  `%LOCALAPPDATA%\WispDesktop`, `WISP_HOME`, `Uninstall\WispDesktop`, `Programs\WispDesktop`,
  `Wisp Desktop.lnk`, classes `WispDesktopShell*`, mutex `Local\WispDesktopShell-`, startup
  value `WispDesktop`, status-line hook `--wisp-statusline`, settings backup
  `settings.json.before-wispdesktop`.
- Legacy protection: `%LOCALAPPDATA%\Wisp` is detected for information only and never read or
  written automatically; uninstall deletes only the WispDesktop profile and only when
  `WISP_HOME` is unset and the user confirms.
- Explicit import `--import-from DIR`: allow-listed fields only (35 fields), destination
  backed up first, malformed source rejected, same-folder import rejected, private data never
  imported. Covered by unit tests and a CLI smoke run.
- Mode model `smooth_core::mode`: preview / compatible / standalone; explicit stages and
  permissions; incompatible transitions and concurrent modes rejected; edition gate refuses
  standalone on `Core`/Home. `wisp --standalone` exits 3 with a clear reason on this PC.
- `wisp --capabilities` and `wisp-recover --capabilities` print the capability table.
- Recovery record `recovery.json` schema 1: owner, session, pid, version, mode, ready flag,
  attempt counter, last good version; written only for non-preview runs, before any takeover;
  marked ready on clean exit; owner/session/schema/product validation; rollback plan.
- `wisp-recover.exe`: `--status`, `--restore` (idempotent), `--reset-config` (keeps damaged
  config, restores newest backup, clears record), `--diagnose` (no private content),
  `--capabilities`, `--help`. Works with no profile, no network, no bar. 2 integration tests.
- Update feed disabled (`FEED_READY = false`), About shows the local-build note; update
  checks make no network call.
- GitHub workflows inactive (`*.yml.disabled`).
- Tests: **184 passed, 0 failed, 1 ignored**; clippy `-D warnings` clean; fmt clean; release
  build produces `wisp.exe` and `wisp-recover.exe`.

## Not implemented / not validated

- **Standalone shell (phases 2–4)**: no file manager, no taskbar replacement, no Shell
  Launcher profile, no sign-in integration. `--standalone` never enables anything, even on a
  supported edition. See [STANDALONE.md](STANDALONE.md).
- **No VM validation** on Enterprise/Education; the edition gate is covered by unit tests
  only. Home cannot run Shell Launcher, so standalone is impossible on the test host.
- **No visible desktop run** of Wisp or WispDesktop on the host: no bar launch, no taskbar
  takeover, no install, no registry/startup/explorer changes were performed by this session.
  Validation used unit/integration tests, CLI options that exit without touching the desktop,
  and `--render` previews.
- Recovery record owner identity uses the display user name + Windows session id, not a SID.
  This is documented as a limit in [RECOVERY.md](RECOVERY.md).
- No code signing.

## Blockers

1. Standalone desktop replacement requires a supported edition (Enterprise/Education) and a
   VM test cycle that this host (Windows 11 Home) cannot provide.
2. The reconstructed baseline cannot be byte-identical to the lost original source/exe; see
   [RECONSTRUCTION.md](RECONSTRUCTION.md).
