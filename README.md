> **This is the old version (v9, C# / .NET 8 + WPF).** The current version is v10, rebuilt in Rust, on the [`main` branch](https://github.com/bahaa-b7a/project-b9). Download v9 from the [v9.0.0 release](https://github.com/bahaa-b7a/project-b9/releases/tag/v9.0.0). It needs the [.NET 8 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/8.0).

# Project B9

Auto-clicker for Windows 11 (x64), .NET 8 + WPF. Successor to B8, rewritten around
one goal: **the smallest possible delay between pressing the trigger and the click
landing — without adding any latency to the rest of the system.**

---

## Build & run

```powershell
# development build + run (still asks for admin)
cd src\B9
dotnet build -c Release
.\bin\Release\net8.0-windows\win-x64\B9.exe

# shippable single file
.\publish.ps1                 # ~2 MB, needs .NET 8 Desktop Runtime
.\publish.ps1 -Mode selfcontained   # ~160 MB, needs nothing
```

`app.test.manifest` is an `asInvoker` copy of the manifest used for UI testing
without a UAC prompt. Build with it via
`dotnet build -p:ApplicationManifest=app.test.manifest`.
It cannot drive elevated windows — that is the whole point of the real manifest.

Settings and logs live in `%AppData%\B9\`.

---

## Channels

| Channel | Sends | Default trigger |
|---|---|---|
| LEFT CLICK | left mouse button | F6 |
| RIGHT CLICK | right mouse button | F7 |
| KEY PRESS | any key you pick (default Space) | F8, disabled by default |

Per channel: **Rate** 1–100 cps, **Hold** 1–99 % of the cycle, **Random** 0–50 %
timing variance (0 = mathematically exact), **Hold / Toggle** mode, on/off switch.

Triggers accept any keyboard key plus Mouse 3 / 4 / 5. Modifier keys are rejected
on purpose (no chords). Esc cancels capture. A trigger can only drive one channel;
assigning it elsewhere clears the old owner.

---

## Architecture

```
RawInputListener  (own thread + hidden window + own message loop)
        │  trigger down/up, ~0 added system latency
        ▼
AppController     (routing only, never touches the dispatcher on this path)
        │  Start / Stop / Toggle + SetEvent
        ▼
ClickEngine       (one Highest-priority thread, parks on a kernel event when idle)
        │  SendInput, zero allocation
        ▼
Windows input stack

MainWindow / MiniWindow / TrayIcon  ← poll counters every 180 ms. The engine
                                       never pushes anything to the UI.
```

### Why Raw Input instead of low-level hooks

`WH_KEYBOARD_LL` / `WH_MOUSE_LL` put your process inside the synchronous delivery
path of **every** keyboard and mouse event on the machine; the system waits on your
callback (up to `LowLevelHooksTimeout`, 300 ms by default, after which Windows
silently drops your hook). Raw Input observes the same events passively. The only
thing it gives up is the ability to swallow a key — which B9 does not need.

### Why one thread and not one per channel

Three spinning threads contend for cores and for the same 1 ms timer resolution.
One scheduler holds an absolute deadline per channel, waits for the earliest, and
services whatever is due. Idle cost is exactly zero: it blocks on an auto-reset
event, and `Start()` from the raw thread wakes it in tens of microseconds.

### Timing

`CreateWaitableTimerExW(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)` covers all but the
final 500 µs, which are spun. The wait is a `WaitForMultipleObjects` over
[timer, wake-event], so a keypress during a wait interrupts it immediately instead
of being queued behind the next deadline.

Deadlines are absolute (`cycleStart + n * cycle`), so error never accumulates. If
the process falls more than four cycles behind (sleep/resume, a stall) it resyncs
instead of firing a burst of catch-up clicks.

Measured worst-case scheduling error is shown live in the footer.

### Feedback-loop immunity

Every injected event carries `0xB9B90009` in `dwExtraInfo`. Raw Input exposes the
same value as `ulExtraInformation`, so the listener discards our own synthetic
input structurally. Binding the key channel's trigger to the key it sends cannot
create a loop.

---

## What changed from B8

| B8 | B9 |
|---|---|
| `SetWindowsHookEx` on keyboard + mouse | Raw Input, passive |
| `new Thread()` + `timeBeginPeriod` **inside** the hook callback | thread created once, parks on an event |
| `Thread.Sleep(1)` + `SpinWait(64)` | high-resolution waitable timer + calibrated spin |
| `sw.Elapsed.Ticks` (allocates a TimeSpan per iteration) | raw `Stopwatch.GetTimestamp()` |
| relative delays, error accumulates | absolute deadlines + resync guard |
| UI mutated from the hook and worker threads, no `Invoke` | engine never touches the UI |
| unbalanced `timeBeginPeriod` / `timeEndPeriod` | refcounted, raised only while clicking |
| `File.AppendAllText` inside the click loop | rate-limited logging, off the hot path |
| settings written on every slider tick | 600 ms debounce + atomic temp-file swap |
| 50 cps, 2 channels | 100 cps, 3 channels |
| hardcoded pixel layout, no DPI manifest | WPF + PerMonitorV2, correct at any scaling on 2K/4K |
| no elevation, silently dead against admin windows | `requireAdministrator` |
| two instances could both hook | single-instance mutex |

---

## Known limits

- Anti-cheat systems can detect `SendInput`-injected input. This is a toy, not a
  cheat tool; do not expect it to survive kernel-level anti-cheat.
- `requireAdministrator` means a UAC prompt on every launch. That is the cost of
  working against elevated windows.
- Raw Input cannot suppress a key, so the trigger also reaches whatever is focused.
  Pick a trigger the target app ignores (F6–F8 are good defaults).
