# Wisp capability and mode matrix

## Modes

| Mode | What owns the desktop | Taskbar | Global keys | Work area | Private data | Recovery record |
| --- | --- | --- | --- | --- | --- | --- |
| Preview (`--try`) | Explorer keeps everything; Wisp is a normal app | not hidden | not claimed | unchanged | off; no reading | none written |
| Compatible (default) | Explorer keeps the desktop; Wisp floats beside it | Wisp may hide Explorer's taskbar, with a note for restore | claimed only while running | reserved only if user enables it | each source needs its own opt-in | written before takeover |
| Standalone (not enabled) | Wisp would be the shell for this user (Shell Launcher) | Windows/Explorer taskbar absent by design | Wisp | Wisp, where supported | each source needs its own opt-in | written before takeover |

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
| Enterprise | `Enterprise` | Yes | "Not enabled in this build", exit code 3 |
| Education | `Education` | Yes | "Not enabled in this build", exit code 3 |
| IoT Enterprise | `IoTEnterprise` | Yes | "Not enabled in this build", exit code 3 |

The gate is `mode::edition_supports_standalone` / `standalone_block_reason`, covered by unit
tests. Success on Enterprise says nothing about Home; testing here was on Home only.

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

The bar runs in one process with a guard process; rendering is Direct2D and light. The
reconstructed baseline exe was ~3.6 MB; the release `wisp.exe` is ~3.6 MB and
`wisp-recover.exe` ~0.44 MB. Memory use was not measured in this session because the app was
not launched visibly; no resource numbers are claimed.
