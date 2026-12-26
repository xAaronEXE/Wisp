# Wisp recovery design

## Record

File: `%LOCALAPPDATA%\WispDesktop\recovery.json` (portable: `%WISP_HOME%\recovery.json`).
Written by Wisp only for non-preview starts, **before** the taskbar or work area is touched.
Preview (`--try`) writes no record.

Schema 1 fields (`smooth_core::recovery::Record`):

| Field | Purpose |
| --- | --- |
| `product` | `Wisp`; records for other products are rejected. |
| `version` | Product version that wrote the record. |
| `schema` | `1`; unknown/future schema is rejected. |
| `owner` | Display user name of the owner. |
| `session` | Windows session id (`ProcessIdToSessionId`). |
| `pid` | Process id of the run. |
| `mode` | `compatible` (standalone is not enabled). |
| `started_at` | Unix seconds. |
| `ready` | `true` only after a clean exit; a crash or kill leaves `false`. |
| `attempts` | Consecutive unclean starts; resets to 0 after a clean exit. |
| `last_good` | Version of the last clean run. |

On start: `recovery::begin` keeps only a previous record of the same product and owner,
resets attempts after a clean run, increments otherwise. On clean exit `main::end_record`
sets `ready = true` when product and pid match.

## Validation

`recovery::validate(record, product, owner, session)` rejects wrong product, unknown schema,
another owner, another session, and empty version. The record contains no window titles,
notification text, clipboard data, paths to user files or secrets.

## Rollback plan

`recovery::rollback_plan(record, owner_ok)` is deterministic and bounded:

- always `RestoreTaskbar` (taskbar note is checked; `taskbar::restore()` is safe to repeat);
- when the record is not ready or the owner check fails: `DisableAutostart` (delete only
  `Run\WispDesktop` and its StartupApproved value) and `KeepRecordForSafeMode`.

## Tool: `wisp-recover.exe`

Console program; no bar, GPU, network or valid config needed.

| Option | Behaviour |
| --- | --- |
| `--status` | Prints product/version, data folder, edition and standalone support, legacy profile presence, config presence, record summary and validation result, taskbar note presence. |
| `--restore` | Restores taskbar, applies the rollback plan, clears WispDesktop startup values, reports whether Explorer answered. Repeating it gives the same result and exit code 0. |
| `--reset-config` | Moves `config.toml` to `config.toml.damaged-<seconds>`, restores the newest `config.toml.backup-*` (from import) if present, otherwise leaves defaults to be created, removes `recovery.json`. |
| `--diagnose` | One line per fact: product, version, edition, session, standalone support, folder/config presence and validity, taskbar note, crash log, record summary. No private content. |
| `--capabilities` | Mode table and edition support. |
| `--help` | Usage. Unknown options exit 2. |

Test mode: when `WISP_TEST` is set (used by integration tests), `--restore` skips registry
deletes and prints a note, so tests never touch the host registry. Real users should not set
`WISP_TEST`.

## Limits

- Owner identity is display user name + session id, not a Windows SID. Another local user
  with the same display name and session number could pass validation; the record is
  advisory and only triggers restore/startup cleanup, never data deletion. SID comparison is
  planned.
- `--reset-config` removes the record even though that is not on the rollback plan; it is an
  explicit user request and keeps a `.damaged` copy.
- `--restore` does not kill a running Wisp process; use `wisp --quit` or Task Manager first
  if the bar is unresponsive.
