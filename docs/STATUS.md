# Wisp status

Version: **0.8.0** · Date: 2026-12-26 · Target: Windows 11 x64 · Host tested: Windows 11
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
- Standalone desktop item actions: right-click menu with Open, Rename and Delete. Rename
  and Delete are limited to direct children of the user and Public Desktop folders; Delete
  uses the Recycle Bin. One DPI and client-size layout drives paint and clicks; the desktop
  is rebuilt on display or scale changes.
- Tests: **202 passed, 0 failed, 1 ignored**; clippy `-D warnings` clean; fmt clean; release
  build produces `wisp.exe`, `wisp-recover.exe` and `wisp-standalone.exe`.

## Not implemented / not validated

- **Standalone phases 2–4 are implemented and gated**: standalone desktop layer window,
  `wisp-standalone.exe` launcher, Shell Launcher registration/removal through
  `WESL_UserSetting`, `--standalone-enable --yes` / `--standalone-disable` /
  `--standalone-status`, SID-checked recovery record (schema 2), recovery removal of Shell
  Launcher, and the VM validation harness `scripts/standalone-vm-check.ps1`. See
  [STANDALONE.md](STANDALONE.md).
- **Not enabled on this PC**: Home cannot run Shell Launcher, no VM validation record
  exists, and nothing was registered or started in standalone mode. Desktop-layer gaps
  (drag-and-drop, copy/cut/paste, new file or folder, icon positions, real wallpaper file)
  are in [STANDALONE.md](STANDALONE.md).
- **No visible desktop run** of Wisp or WispDesktop on the host: no bar launch, no taskbar
  takeover, no install, no registry/startup/explorer changes were performed by this session.
  Validation used unit/integration tests, CLI options that exit without touching the desktop,
  and `--render` previews.
- Recovery record schema 2 uses the Windows user SID and display name plus session id; a
  record without a matching SID is rejected.
- No code signing.

## Blockers

1. Standalone startup needs a disposable Enterprise/Education/IoT Enterprise VM run of
   `scripts/standalone-vm-check.ps1` to write a validation record; this Windows 11 Home host
   cannot provide it, so enabling is refused here even though the phases are implemented.
   The script now works on a clean VM: it writes a temporary record, enables Wisp, saves each
   confirmed check across sign-out/reboot, and keeps only the final record after all nine
   checks pass; a failed or aborted run turns standalone off and removes the temporary record.
2. The reconstructed baseline cannot be byte-identical to the lost original source/exe; see
   [RECONSTRUCTION.md](RECONSTRUCTION.md).
