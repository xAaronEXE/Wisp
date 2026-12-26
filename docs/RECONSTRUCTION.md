# How this baseline was recovered

The original customized Wisp 0.5.0 checkout and its snapshot archive were removed from this PC by an outside process while the repository was being inspected (about 2026-12-26 02:06 local time). Before that happened, the snapshot and original binary hashes were verified:

- Snapshot `WispLite-baseline.zip`: SHA-256 `f0e638329a897e3cecd04eada73158aef9f25ee6d44cef7b4b278207175fb059`
- Original `target/release/wisp.exe`: 3,585,024 bytes, SHA-256 `e665e5f0c1e984729656ad60431e6495f0c082842a341f6287324e1d8ef5dc97`
- Original HEAD: upstream `fursonek/smooth` v0.5.0, commit `42bcc18a8b64c7e0c5b82c5d0191aff53a04daea`, shallow, with 27 modified files.

This baseline is reconstructed from the full upstream history at that commit plus the local changes that were observed before the loss. The changes that were preserved in the diff output, the guardian review history and the files read from disk are applied here. The following parts were lost and were recreated:

- `crates/shell/res/smooth.ico` (36,539 bytes originally) is replaced by a newly drawn navy/white/teal icon at 16, 20, 24, 32, 48, 64, 128 and 256 pixels.
- Two small local edits whose exact content was not recorded (`crates/shell/src/overlay.rs`) are not included.
- The "Clear all notifications" button is reimplemented from the product requirements: a fixed button, outside the scrolling notification list, visible only when notifications exist, with a note that Windows is asked to dismiss them too.

The reconstructed baseline has its own tests: see `STATUS.md` in each product repository.
