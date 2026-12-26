# Wisp

Wisp is a local, GPL-3.0-only fork of [Smooth v0.5.0](https://github.com/fursonek/smooth/tree/v0.5.0) by the Smooth contributors. Modified on December 26, 2026. It keeps the original Rust workspace and ships as a single Windows executable with a new icon.

The bottom gap is 4 logical pixels. Top placement remains at 8. Clipboard history, screenshot offers, Windows notification reading, login code suggestions, screen time, Codex and T3 usage, and periodic update checks start off. Enable only the features you want in Settings. Turning a feature off does not erase previously saved data.

Build with Rust and the Visual Studio C++ tools on Windows 11 x64.

```powershell
cargo test --workspace --locked
cargo build --release --locked
.\target\release\wisp.exe --try
```

Preview leaves the Windows taskbar and shortcuts active. Running without arguments starts the full shell. Use Settings → About → Quit to exit. The command-line options include `--quit`, `--restore`, `--install` and `--uninstall`. Settings live in `%LOCALAPPDATA%\Wisp` unless overridden with `WISP_HOME`.

This unsigned build has no Wisp release feed. Rebuild locally for changes. Smooth releases will not upgrade Wisp.

---

## Original Smooth documentation

The following material describes the upstream version, including its original defaults, download links, screenshots and measurements. Use the Wisp instructions above for this fork.

<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, and one pill that grows into whatever you need.</p>

![Dark theme: quick settings, home panel and Start above the bar](docs/images/dark.jpg)

Smooth takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings. It is one native program
written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background service, no account.

> **State: 0.5, early.** It runs, and it is careful with your taskbar, but it is young, so expect
> rough edges. `smooth --try` starts it next to the normal taskbar and changes nothing.

## What it does

**The bar** has one island per thing: apps, date and weather, memory, processor, disks, network, AI plan limits, GitHub
activity, screen time, wallpaper. Drag islands and apps to reorder them. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at the bottom or at the top, and always in the middle, whatever is on it. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a volume change, a microphone or camera in use, a login code to copy. Click it and it becomes the home panel:
player with seeking, timer and focus mode; stash; to-do list, notifications, calendar.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>. **Start and search** open with the Windows key. **Alt+Tab**
shows live windows. **Quick settings** hold Wi-Fi, Bluetooth, sound output, brightness, power mode, colour picker,
night light, and notification-area icons. **AI plan limits** are one small mark on the bar.

Colours follow the wallpaper. There is a dark and a light theme, English and Polish, keyboard control everywhere, names
and values for screen readers, and no movement when Windows is told to show no animations.

## Your taskbar always comes back

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Wisp quits, crashes or is killed, that one puts the taskbar back.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `wisp --restore`.

## Getting it

```powershell
.\target\release\wisp.exe --try        beside the Windows taskbar, no keys taken
.\target\release\wisp.exe              the real thing
.\target\release\wisp.exe --install    copies it to your programs, with a shortcut
```

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it. Settings, to-dos and the rest live in
`%LOCALAPPDATA%\Wisp`; `config.toml` can be edited by hand.

Needs Windows 11 on x64.

## Privacy

There is no telemetry and no account. Update checks are off by default in this fork. Everything else talks to the network
only once you switch it on.

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Smooth is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
