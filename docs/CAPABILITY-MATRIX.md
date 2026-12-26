# Wisp capability and mode matrix

## Modes

| Mode | What owns the desktop | Taskbar | Global keys | Work area | Private data | Recovery record |
| --- | --- | --- | --- | --- | --- | --- |
| Preview (`--try`) | Explorer keeps everything; Wisp is a normal app | not hidden | not claimed | unchanged | off; no reading | none written |
| Compatible (default) | Explorer keeps the desktop; Wisp floats beside it | Wisp may hide Explorer's taskbar, with a note for restore | claimed only while running | reserved only if user enables it | each source needs its own opt-in | written before takeover |
| Standalone (gated) | Wisp is the shell for this user via Shell Launcher | Windows/Explorer taskbar absent by design; Wisp provides the bar, tray host and desktop layer | Wisp | Wisp, where supported | each source needs its own opt-in | written before takeover, with mode `standalone` |

`State` values (`Preview`, `CompatibleStarting`, `CompatibleActive`, `StandaloneStarting`,
`StandaloneActive`, `Recovering`, `SafeMode`, `ShuttingDown`) each return explicit answers
from `may_hide_taskbar`, `may_claim_keys`, `may_change_work_area`, `may_read_private`,
`may_write_recovery` and `is_ready`. `mode::transition` rejects everything else, including
preview → compatible-active and active-compatible → active-standalone; `mode::check_start`
rejects a second conflicting mode in the same session.

## Editions (Windows 11)

| Edition | `EditionID` | Shell Launcher supported | Wisp standalone in this build |
| --- | --- | --- | --- |
| Home | `Core` | No | Refused with explanation, exit code 3 |
| Pro | `Professional` | No (not a Shell Launcher edition) | Refused |
| Enterprise | `Enterprise` | Yes | Gated: needs admin, Safe Mode off, matching VM validation record, `--standalone-enable --yes`; refused without a record |
| Education | `Education` | Yes | Gated the same way; refused without a record |
| IoT Enterprise | `IoTEnterprise` | Yes | Gated the same way; refused without a record |

The gate is `mode::edition_supports_standalone` / `standalone_block_reason`, plus
`standalone::registration_gates` and `session_gates` (Safe Mode, elevation, validation
record and edition match, consent tied to edition, launcher proof, fewer than 3 unclean
starts), covered by unit tests. Success on Enterprise says nothing about Home; testing here
was on Home only, and no VM validation record exists for this build.

## What Windows always keeps

Even a completed standalone Wisp never owns or replaces:

- the lock screen and sign-in UI, Ctrl+Alt+Delete, UAC secure desktop, credential prompts;
- Windows Update / servicing, drivers, Secure Boot, Defender, DWM composition and its
  graphics stack;
- Edge/WebView2, the Windows notification platform, and Group Policy enforcement;
- system recovery / WinRE / Safe Mode.

Safe mode: `wisp-recover --status`/`--restore`/`--reset-config` work from a terminal or Task
Manager without Explorer integration, GPU composition or network.

## Resource expectations

The bar runs in one process with a guard process; rendering is Direct2D and light. The reconstructed baseline exe was ~3.6 MB; the 0.8.0 release `wisp.exe` is ~3.71 MB,
`wisp-recover.exe` ~0.56 MB and `wisp-standalone.exe` ~0.37 MB. Memory use was not measured in this session because the app was
not launched visibly; no resource numbers are claimed.
