# Wisp privacy

Wisp detects local Claude Desktop plan history and local percentage feeds in
the Wisp usage directory. These stay on this PC. When Codex is enabled, Wisp
starts the installed Codex app server over local pipes and asks for account
limits. Codex may contact its service using its own sign-in. Wisp does not
read Codex conversation logs or handle account tokens. No browser extension
is needed. GPU analytics use Windows performance counters and resolve app
names locally while the list is open.

Wisp is local-first free software: no telemetry, no accounts, no ads, no update nagging.

## Defaults

The following sources are off unless you enable them. Clipboard history, screen time,
GitHub/calendar feeds, AI limits (T3 / Codex and custom sources), notification reading,
alert codes and screenshots, Claude Code status-line hook, and weather town. Update checking
is disabled (`release::FEED_READY = false`); no GitHub release request is made.

## Legacy profile

The old profile `%LOCALAPPDATA%\Wisp` belongs to Wisp 0.5.0. Wisp 0.6.0 never reads or writes
it automatically. `--import-from DIR` reads only `DIR\config.toml` after you name the folder,
and only the allow-listed fields in `smooth_core::profile::IMPORTABLE` are copied. Clipboard
history, screen time, notes, notifications, stash, todos, events, timers, AI accounts and
secrets are never copied, even if present in the source. Import backs up the destination
config first.

## Local storage

`%LOCALAPPDATA%\WispDesktop` (or `WISP_HOME`): `config.toml`, feature data you enabled,
`recovery.json`, `crash.txt`, `taskbar.txt`. The recovery record holds product, version,
user name, session, pid, mode, timestamps and attempt counters only.

## Diagnostics and recovery

`wisp-recover --diagnose` prints edition, session, folder/config presence, taskbar note,
crash log presence and recovery summary. It does not print window titles, notification text,
clipboard content, notes or screenshots.

## Uninstall

`wisp --uninstall` asks before deleting the WispDesktop profile; with `WISP_HOME` set it
never deletes that folder. Nothing outside the WispDesktop namespace and your own confirmed
profile folder is removed. Delete `%LOCALAPPDATA%\Wisp\` yourself if you no longer need the
old 0.5.0 data.
