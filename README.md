<p align="center">
  <img src="docs/img/icon.png" width="128" alt="B9 icon">
</p>

<h1 align="center">B9 Auto Clicker</h1>

<p align="center">
  <b>A free, open-source auto clicker for Windows that gives every app its own settings and switches them by itself.</b><br>
  Super light and fast: one 6 MB <code>B9.exe</code>. No installer, no runtime, no ads.
</p>

<p align="center">
  <a href="https://github.com/bahaa-b7a/b9-auto-clicker/releases/latest/download/B9.exe"><img src="https://img.shields.io/badge/Download-B9.exe-FF7A1A?style=for-the-badge&labelColor=0B0C0E" alt="Download B9.exe"></a>
  <a href="https://bahaa-b7a.github.io/b9-auto-clicker/"><img src="https://img.shields.io/badge/Try_it-in_your_browser-00E5C8?style=for-the-badge&labelColor=0B0C0E" alt="Try it in your browser"></a>
  <a href="https://github.com/bahaa-b7a/b9-auto-clicker/releases"><img src="https://img.shields.io/github/downloads/bahaa-b7a/b9-auto-clicker/total?style=for-the-badge&labelColor=0B0C0E&color=FF3FB4" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-FFB020?style=for-the-badge&labelColor=0B0C0E" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/License-MIT-white?style=for-the-badge&labelColor=0B0C0E" alt="MIT license">
</p>

<p align="center">
  <img src="docs/img/demo.gif" width="760" alt="B9 Auto Clicker: switching profiles, dragging the click rate and opening the multiplier">
</p>

<p align="center"><a href="https://bahaa-b7a.github.io/b9-auto-clicker/#preview">Play with the real interface in your browser</a>, no download needed.</p>

## Why B9

- **A profile for every app.** B9 sees which app is in front and loads its settings by itself. Apps without a profile use **Global**, or B9 pauses there with *Only my apps*.
- **Super light and fast.** One 6 MB native Rust file. Opens in under a second and idles below 1% of one CPU core.
- **Three channels.** Left click (`F6`), right click (`F7`) and a key press (`F8`), each held or toggled, with its own rate (1–100/s), hold time and randomness. Any key or mouse button can be the trigger.
- **Click multiplier.** Adds up to ×5 clicks on top of your own fast clicking.
- **Precise timing.** A high-priority engine keeps jitter well under a millisecond.
- **Never in the way.** Shrink it to an always-on-top pill or hide it in the tray.

Good for idle and clicker games, repetitive clicking or typing at work, and stress-testing your own apps.

<p align="center">
  <img src="docs/img/multiplier.png" width="49%" alt="Click multiplier">
  <img src="docs/img/picker.png" width="49%" alt="Adding an app">
</p>

## Get started

1. Download **[B9.exe](https://github.com/bahaa-b7a/b9-auto-clicker/releases/latest/download/B9.exe)** from the latest release.
2. Run it. Windows asks once for admin rights so B9 can also click inside apps that run as admin.
3. Hold `F6` to left-click, `F7` to right-click. Click **Add app** to give a game or tool its own settings.

Settings are saved in `%APPDATA%\B9`. To remove B9, delete the exe and that folder.

| Option | What it does |
| --- | --- |
| `--no-elevate` | Run without asking for admin rights |
| `--selftest` | Run a timing test and write the result to `%APPDATA%\B9\selftest.txt` |

## Build it yourself

With the Rust toolchain (stable, MSVC) on Windows:

```powershell
cd rust
cargo build --release   # rust\target\release\B9.exe
```

The UI lives in `rust/src/ui`, the click engine in `rust/src/core`.

## Older versions

**v9** was written in C# with .NET 8 and WPF, with one set of settings for all apps. Download it from the [v9.0.0 release](https://github.com/bahaa-b7a/b9-auto-clicker/releases/tag/v9.0.0) (needs the [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/8.0)). Its code is on the [`v9-csharp` branch](https://github.com/bahaa-b7a/b9-auto-clicker/tree/v9-csharp).

## Use it fairly

Many online games forbid auto-clickers, so check the rules first. Licensed [MIT](LICENSE).
