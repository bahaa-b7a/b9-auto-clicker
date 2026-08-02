using System.Windows.Forms;

namespace B9.Core;

/// <summary>
/// Global trigger detection built on Raw Input (WM_INPUT) instead of
/// WH_KEYBOARD_LL / WH_MOUSE_LL.
///
/// Why this matters: a low-level hook inserts your process into the synchronous
/// delivery path of *every* keyboard and mouse event on the machine — the system
/// blocks on your callback (up to LowLevelHooksTimeout). Raw Input is a passive
/// notification: it observes the same events with zero added latency to the game
/// underneath. The trade-off is that Raw Input cannot swallow a key, which is
/// exactly the behaviour B9 does not need.
///
/// The listener owns a dedicated thread with its own hidden window and message
/// loop, so trigger detection is completely independent of the WPF UI thread.
/// </summary>
internal sealed unsafe class RawInputListener : IDisposable
{
    private const int WS_EX_TOOLWINDOW = 0x00000080;
    private const int WS_EX_NOACTIVATE = 0x08000000;
    private const uint WM_QUIT = 0x0012;

    private sealed class Sink : NativeWindow
    {
        public RawInputListener? Owner;

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == Native.WM_INPUT)
            {
                Owner?.OnRawInput(m.LParam);
                // must still reach DefWindowProc for cleanup
            }
            else if (m.Msg == Native.WM_CLOSE)
            {
                Native.PostMessageW(IntPtr.Zero, WM_QUIT, IntPtr.Zero, IntPtr.Zero);
                return;
            }
            base.WndProc(ref m);
        }
    }

    private Thread? _thread;
    private Sink? _sink;
    private IntPtr _hwnd;
    private readonly ManualResetEventSlim _ready = new(false);
    private readonly bool[] _keyDown = new bool[256];
    private volatile bool _running;

    /// <summary>Fired on the listener thread. (kind, virtualKey, isDown)</summary>
    public event Action<BindKind, ushort, bool>? Trigger;

    /// <summary>
    /// Physical left/right mouse button, on the listener thread. (isLeft, isDown)
    /// Synthetic clicks are filtered out upstream by the dwExtraInfo signature, so
    /// this only ever reports the user's real hardware.
    /// </summary>
    public event Action<bool, bool>? MouseButton;

    /// <summary>Fired once if raw-input registration fails.</summary>
    public event Action<string>? Failed;

    public bool IsHealthy { get; private set; }

    public void Start()
    {
        if (_running) return;
        _running = true;

        _thread = new Thread(Pump)
        {
            IsBackground = true,
            Name = "B9.RawInput",
            Priority = ThreadPriority.AboveNormal
        };
        _thread.Start();
        _ready.Wait(3000);
    }

    private void Pump()
    {
        try
        {
            _sink = new Sink { Owner = this };
            _sink.CreateHandle(new CreateParams
            {
                Caption = "B9.RawInput",
                X = 0,
                Y = 0,
                Width = 0,
                Height = 0,
                Style = 0,
                ExStyle = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                Parent = IntPtr.Zero
            });
            _hwnd = _sink.Handle;

            var devices = stackalloc Native.RAWINPUTDEVICE[2];
            devices[0] = new Native.RAWINPUTDEVICE
            {
                usUsagePage = 0x01,
                usUsage = 0x06, // keyboard
                dwFlags = Native.RIDEV_INPUTSINK,
                hwndTarget = _hwnd
            };
            devices[1] = new Native.RAWINPUTDEVICE
            {
                usUsagePage = 0x01,
                usUsage = 0x02, // mouse
                dwFlags = Native.RIDEV_INPUTSINK,
                hwndTarget = _hwnd
            };

            if (!Native.RegisterRawInputDevices(devices, 2, (uint)sizeof(Native.RAWINPUTDEVICE)))
            {
                int err = System.Runtime.InteropServices.Marshal.GetLastWin32Error();
                Failed?.Invoke($"RegisterRawInputDevices failed (Win32 {err})");
            }
            else
            {
                IsHealthy = true;
            }

            _ready.Set();

            while (_running && Native.GetMessageW(out var msg, IntPtr.Zero, 0, 0) > 0)
                Native.DispatchMessageW(ref msg);
        }
        catch (Exception ex)
        {
            Services.Log.Error("RawInputListener", ex);
            Failed?.Invoke(ex.Message);
            _ready.Set();
        }
        finally
        {
            try { _sink?.DestroyHandle(); } catch { /* shutting down */ }
        }
    }

    private void OnRawInput(IntPtr hRawInput)
    {
        byte* buf = stackalloc byte[96];
        uint size = 96;
        uint hdrSize = (uint)sizeof(Native.RAWINPUTHEADER);

        if (Native.GetRawInputData(hRawInput, Native.RID_INPUT, buf, &size, hdrSize) == unchecked((uint)-1))
            return;

        uint type = *(uint*)buf;
        byte* data = buf + hdrSize;

        if (type == Native.RIM_TYPEKEYBOARD)
        {
            uint extra = *(uint*)(data + 12);
            if (extra == InputSender.Signature) return; // our own synthetic key

            ushort flags = *(ushort*)(data + 2);
            ushort vk = *(ushort*)(data + 6);
            if (vk == 0 || vk >= 256) return;

            bool down = (flags & Native.RI_KEY_BREAK) == 0;
            if (_keyDown[vk] == down) return; // swallow auto-repeat
            _keyDown[vk] = down;

            Trigger?.Invoke(BindKind.Key, vk, down);
        }
        else if (type == Native.RIM_TYPEMOUSE)
        {
            uint extra = *(uint*)(data + 20);
            if (extra == InputSender.Signature) return; // our own synthetic click

            ushort btn = *(ushort*)(data + 4);
            if (btn == 0) return;

            if ((btn & Native.RI_MOUSE_LEFT_DOWN) != 0) MouseButton?.Invoke(true, true);
            else if ((btn & Native.RI_MOUSE_LEFT_UP) != 0) MouseButton?.Invoke(true, false);

            if ((btn & Native.RI_MOUSE_RIGHT_DOWN) != 0) MouseButton?.Invoke(false, true);
            else if ((btn & Native.RI_MOUSE_RIGHT_UP) != 0) MouseButton?.Invoke(false, false);

            if ((btn & Native.RI_MOUSE_MIDDLE_DOWN) != 0) Trigger?.Invoke(BindKind.MouseMiddle, 0, true);
            else if ((btn & Native.RI_MOUSE_MIDDLE_UP) != 0) Trigger?.Invoke(BindKind.MouseMiddle, 0, false);

            if ((btn & Native.RI_MOUSE_BUTTON_4_DOWN) != 0) Trigger?.Invoke(BindKind.MouseX1, 0, true);
            else if ((btn & Native.RI_MOUSE_BUTTON_4_UP) != 0) Trigger?.Invoke(BindKind.MouseX1, 0, false);

            if ((btn & Native.RI_MOUSE_BUTTON_5_DOWN) != 0) Trigger?.Invoke(BindKind.MouseX2, 0, true);
            else if ((btn & Native.RI_MOUSE_BUTTON_5_UP) != 0) Trigger?.Invoke(BindKind.MouseX2, 0, false);
        }
    }

    public void Dispose()
    {
        if (!_running) return;
        _running = false;

        if (_hwnd != IntPtr.Zero)
            Native.PostMessageW(_hwnd, Native.WM_CLOSE, IntPtr.Zero, IntPtr.Zero);

        _thread?.Join(1000);
        _ready.Dispose();
    }
}
