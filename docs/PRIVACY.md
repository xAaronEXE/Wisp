# Wisp privacy

Wisp is local-first free software: no telemetry, no accounts, no ads, no update nagging.

## Defaults

Every private data source is off unless you enable it: clipboard history, screen time,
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
