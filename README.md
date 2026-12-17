<p align="center">
  <img src="docs/img/icon.png" width="128" alt="B9 icon">
</p>

<h1 align="center">Project B9</h1>

<p align="center">
  <b>A fast, good-looking auto-clicker for Windows, with a profile for every app.</b><br>
  Super light and fast: one 6 MB <code>B9.exe</code>. No installer, no runtime, no ads.
</p>

<p align="center">
  <a href="https://github.com/bahaa-b7a/project-b9/releases/latest/download/B9.exe"><img src="https://img.shields.io/badge/Download-B9.exe-00E5C8?style=for-the-badge&labelColor=0B0C0E" alt="Download B9.exe"></a>
  <a href="https://bahaa-b7a.github.io/project-b9/"><img src="https://img.shields.io/badge/Website-open-FF3FB4?style=for-the-badge&labelColor=0B0C0E" alt="Website"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-FFB020?style=for-the-badge&labelColor=0B0C0E" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/Rust-egui-white?style=for-the-badge&labelColor=0B0C0E" alt="Built with Rust">
  <img src="https://img.shields.io/badge/Size-6%20MB-00E5C8?style=for-the-badge&labelColor=0B0C0E" alt="6 MB">
</p>

<p align="center">
  <img src="docs/img/main.png" width="760" alt="B9 main window">
</p>

## Why B9

- **Super light and fast.** Native Rust in a single 6 MB file with nothing to install. The window opens in under a second, and while it waits B9 uses less than 1% of one CPU core.
- **A profile for every app.** B9 watches which app is in front and loads its settings by itself. Apps without a profile use **Global**, or B9 pauses there if you turn on *Only my apps*.
- **Three channels.** Left click (`F6`), right click (`F7`) and a key press (`F8`). Each one can be held or toggled, with its own rate (1 to 100 per second), hold time and randomness. Any key or mouse button can be the trigger.
- **Click multiplier.** Adds up to ×5 clicks on top of your own fast clicking, once you pass a speed you choose.
- **Precise timing.** A high-priority engine with a high-resolution timer keeps jitter well under a millisecond.
- **Never in the way.** Shrink B9 to a small always-on-top pill, or hide it in the tray. Opening it again brings the same window back; it never starts a second copy.
- **Made to look good.** Dark charcoal surfaces, neon accents, and live dot-matrix effects that react to your mouse.

<p align="center">
  <img src="docs/img/multiplier.png" width="49%" alt="Click multiplier">
  <img src="docs/img/picker.png" width="49%" alt="Adding an app">
</p>

## Get started

1. Download **[B9.exe](https://github.com/bahaa-b7a/project-b9/releases/latest/download/B9.exe)** from the latest release.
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

**v9** was written in C# with .NET 8 and WPF, with one set of settings for all apps. Download it from the [v9.0.0 release](https://github.com/bahaa-b7a/project-b9/releases/tag/v9.0.0) (needs the [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/8.0)). Its code is on the [`v9-csharp` branch](https://github.com/bahaa-b7a/project-b9/tree/v9-csharp).

## Use it fairly

Many online games forbid auto-clickers. Check the rules of the game or service before you use B9 there.

## License

[MIT](LICENSE). Use it, change it, share it.
