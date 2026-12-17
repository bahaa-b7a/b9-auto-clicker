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

- **A profile for every app.** B9 watches which app is in front and loads its settings by itself: fast clicks in your game, slow ones in your browser, nothing at all on your desktop. Apps without a profile use **Global**, or B9 pauses there if you turn on *Only my apps*.
- **Super light and fast.** Native Rust in a single 6 MB file with nothing to install. The window opens in under a second, and while it waits B9 uses less than 1% of one CPU core.
- **Three channels.** Left click (`F6`), right click (`F7`) and a key press (`F8`). Each one can be held or toggled, with its own rate (1 to 100 per second), hold time and randomness. Any key or mouse button can be the trigger.
- **Click multiplier.** Adds up to ×5 clicks on top of your own fast clicking, once you pass a speed you choose.
- **Precise timing.** A high-priority engine with a high-resolution timer keeps jitter well under a millisecond.
- **Never in the way.** Shrink B9 to a small always-on-top pill, or hide it in the tray. Opening it again brings the same window back; it never starts a second copy.
- **Made to look good.** Dark charcoal surfaces, neon accents, and live dot-matrix effects that react to your mouse.

<p align="center">
  <img src="docs/img/multiplier.png" width="49%" alt="Click multiplier">
  <img src="docs/img/picker.png" width="49%" alt="Adding an app">
</p>

## Good for

- **Idle and clicker games**, and any game that lets you automate clicking.
- **Repetitive work**: clicking through lists, forms and dialogs, or pressing the same key over and over.
- **Testing**: hammering a button or a page to see how your own app holds up.

## B9 and OP Auto Clicker

OP Auto Clicker is the best-known free auto clicker, and it does some things B9 does not. Here is an honest side by side.

| | B9 | OP Auto Clicker |
| --- | :---: | :---: |
| Free and open source | ✅ | ✅ |
| Portable, nothing to install | ✅ | ✅ |
| Separate settings per app, switched by itself | ✅ | — |
| Left and right click | ✅ | ✅ |
| Middle, double and triple click | — | ✅ |
| Repeat a keyboard key | ✅ | — |
| Hold-to-click mode as well as start/stop | ✅ | — |
| Random timing | ✅ | — |
| Click multiplier for your own clicks | ✅ | — |
| Click at a fixed spot on the screen | — | ✅ |
| Stop after a set number of clicks | — | ✅ |
| Change the hotkeys | ✅ | ✅ |
| Also on macOS and Android | — | ✅ |

— means the feature is not offered, or for OP Auto Clicker not listed on [its official site](https://www.opautoclicker.com/) (checked December 2026).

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

You need the Rust toolchain (stable, MSVC) on Windows.

```powershell
cd rust
cargo build --release
# the app is at rust\target\release\B9.exe
```

The icon is drawn by `tools/make_icon.py` (Python + Pillow).

## How it is built

| Part | Where |
| --- | --- |
| Window and effects | `rust/src/ui` (eframe/egui on OpenGL) |
| Click engine, hotkeys, raw input | `rust/src/core` |
| Per-app profiles | `rust/src/profiles.rs`, `rust/src/state.rs` |
| Tray, single instance | `rust/src/shell.rs` |

## Older versions

**v9** was written in C# with .NET 8 and WPF, with one set of settings for all apps. Download it from the [v9.0.0 release](https://github.com/bahaa-b7a/b9-auto-clicker/releases/tag/v9.0.0) (needs the [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/8.0)). Its code is on the [`v9-csharp` branch](https://github.com/bahaa-b7a/b9-auto-clicker/tree/v9-csharp).

## Use it fairly

Many online games forbid auto-clickers. Check the rules of the game or service before you use B9 there.

## License

[MIT](LICENSE). Use it, change it, share it.
