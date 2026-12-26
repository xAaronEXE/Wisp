# Wisp standalone shell — status and design

## Honest summary

Standalone mode (Wisp as the user's desktop shell) is **designed and gated, not built**.
This build ships phase 1: mode model, edition gate, protected profile, import, recovery record
and recovery tool. Phases 2–4 below are not implemented, and `wisp --standalone` never
enables anything.

## Edition gate

Microsoft Shell Launcher is only supported on Enterprise, Education and IoT Enterprise
editions. Windows 11 Home (`EditionID Core`) and Pro cannot use it. Wisp checks
`EditionID` from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`:

- Home/Pro/unknown: `wisp --standalone` prints the reason and exits with code 3.
- Enterprise/Education/IoT Enterprise: the gate passes, but this build still refuses with
  "not enabled in this build" because the shell process, registration and recovery cycle do
  not exist yet. Nothing is changed on disk or in the registry.

## Planned phases

1. **Done**: mode/stage permissions, edition gate, namespace isolation (`WispDesktop`),
   profile import, recovery record, independent recovery tool, tests.
2. **Not done**: standalone shell process — desktop surface without Explorer's taskbar,
   file manager, Start/search, window switching, notifications, session events
   (lock/unlock, sign-in/out, suspend/resume, display changes).
3. **Not done**: registration through Shell Launcher (WMI `Win32_ShellLauncher` on supported
   editions) or a documented supported mechanism, with explicit user opt-in; never patching
   `winlogon\Shell` or Explorer policy.
4. **Not done**: validation in a disposable VM on a supported edition: clean sign-in,
   recovery after crash, rollback to Explorer shell, updates/servicing with Wisp as shell,
   multi-user and lock screen behaviour, and safe-mode recovery.

## Readiness gates before enabling

- Phase 2 shell covers the desktop loop and has an automated smoke test.
- Phase 3 registration is reversible from `wisp-recover --restore` and from Safe Mode / WinRE.
- Phase 4 passes in a VM on Enterprise/Education; Home is documented as unsupported and the
  program refuses there.
- Recovery record owner/session validation is strengthened (SID) and tested across users.
- Privacy defaults stay off; no telemetry; update feed remains disabled until a product feed
  exists.

## Why Home cannot run it

Home has no Shell Launcher feature. Alternatives such as replacing the `Shell` registry
value or Explorer policies are unsupported, break servicing and can leave a machine without a
desktop. Wisp will not use them. On Home, use WispLite (Explorer companion) or Wisp in
compatible mode.
