# Project B9 v10 (Rust)

Windows auto-clicker with per-app profiles. One self-contained `B9.exe`; settings live in `%APPDATA%\B9`.

- **Per-app profiles.** B9 follows the app in front and loads its profile. Apps without one use **Global**, or pause if *Only my apps* is on.
- **Channels.** Left click (F6), right click (F7), key press (F8, off by default). Each has hold/toggle, rate, hold %, random.
- **Multiplier.** Duplicates your own fast clicks above an engage rate.
- **Single instance.** Opening B9 again brings the running window back (from tray or mini pill), with no second copy and no second UAC prompt.
- **Mini pill / tray.** Title-bar buttons shrink B9 to an always-on-top pill or hide it to the tray.

## Layout

| Path | What |
|---|---|
| `rust/` | Source (eframe/egui UI, windows-sys) |
| `publish/B9.exe` | Latest build |
| `C:\app\project b9\B9.exe` | Installed copy the desktop shortcut runs |
| `_old-csharp/` | Archived C# version (v9) |

## Build

```powershell
.\publish.ps1
```

Flags: `--no-elevate` skips the admin prompt; `--selftest` runs a timing test and writes `%APPDATA%\B9\selftest.txt`.
