using System.Windows;
using B9.Services;

namespace B9.Core;

public enum CaptureTarget { None, TriggerLeft, TriggerRight, TriggerKey, SendKey }

/// <summary>
/// Owns the engine + listener and routes triggers. Deliberately thin: the raw
/// thread reaches the engine through here without ever touching the dispatcher,
/// so hotkey → first click stays in the tens-of-microseconds range.
/// </summary>
public sealed class AppController : IDisposable
{
    public ClickEngine Engine { get; }
    public ClickMultiplier Multiplier { get; }
    public AppSettings Settings { get; }
    private readonly RawInputListener _listener = new();

    private readonly HotkeyBinding[] _triggers = new HotkeyBinding[3];
    private readonly bool[] _toggle = new bool[3];
    private readonly bool[] _enabled = new bool[3];
    private readonly bool[] _held = new bool[3];

    private volatile int _capture = (int)CaptureTarget.None;

    /// <summary>Raised on the UI thread after a binding or mode changes.</summary>
    public event Action? Changed;

    /// <summary>Raised on the UI thread when something is wrong (raw input, SendInput).</summary>
    public event Action<string>? Fault;

    public string? FaultMessage { get; private set; }

    public AppController()
    {
        Settings = AppSettings.Load();
        Engine = new ClickEngine();
        Multiplier = new ClickMultiplier(Engine);

        ApplySettingsToEngine();

        _listener.Trigger += OnTrigger;
        _listener.MouseButton += Multiplier.OnMouseButton;
        _listener.Failed += msg =>
        {
            FaultMessage = msg;
            Log.Warn("RawInput", msg);
            Dispatch(() => Fault?.Invoke(msg));
        };
        _listener.Start();
    }

    // ── settings plumbing ────────────────────────────────────────────────────
    private ChannelSettings Cfg(ChannelId id) => id switch
    {
        ChannelId.Left => Settings.Left,
        ChannelId.Right => Settings.Right,
        _ => Settings.Key
    };

    private void ApplySettingsToEngine()
    {
        foreach (ChannelId id in new[] { ChannelId.Left, ChannelId.Right, ChannelId.Key })
        {
            var c = Cfg(id);
            int i = (int)id;
            Engine.SetCps(id, c.Cps);
            Engine.SetHold(id, c.Hold);
            Engine.SetVariance(id, c.Variance);
            _toggle[i] = c.Toggle;
            _enabled[i] = c.Enabled;
            _triggers[i] = HotkeyBinding.Deserialize(c.Trigger, HotkeyBinding.None);
        }
        Engine.SetSendKey(Settings.SendKey);

        foreach (bool left in new[] { true, false })
        {
            var m = left ? Settings.LeftMultiplier : Settings.RightMultiplier;
            Multiplier.SetMultiplier(left, m.Multiplier);
            Multiplier.SetActivation(left, m.ActivationCps);
            Multiplier.SetEnabled(left, m.Enabled);
        }
    }

    // ── multiplier plumbing ──────────────────────────────────────────────────
    private MultiplierSettings MultCfg(bool left) => left ? Settings.LeftMultiplier : Settings.RightMultiplier;

    public void SetMultEnabled(bool left, bool v)
    {
        Multiplier.SetEnabled(left, v);
        MultCfg(left).Enabled = v;
        Settings.SaveDeferred();
    }

    public void SetMultValue(bool left, double v)
    {
        Multiplier.SetMultiplier(left, v);
        MultCfg(left).Multiplier = Multiplier.GetMultiplier(left);
        Settings.SaveDeferred();
    }

    public void SetMultActivation(bool left, double v)
    {
        Multiplier.SetActivation(left, v);
        MultCfg(left).ActivationCps = Multiplier.GetActivation(left);
        Settings.SaveDeferred();
    }

    public HotkeyBinding GetTrigger(ChannelId id) => _triggers[(int)id];
    public bool GetToggle(ChannelId id) => _toggle[(int)id];
    public bool GetEnabled(ChannelId id) => _enabled[(int)id];

    public void SetToggle(ChannelId id, bool v)
    {
        _toggle[(int)id] = v;
        Cfg(id).Toggle = v;
        if (!v) Engine.Stop(id);
        Settings.SaveDeferred();
    }

    public void SetEnabled(ChannelId id, bool v)
    {
        _enabled[(int)id] = v;
        Cfg(id).Enabled = v;
        if (!v) Engine.Stop(id);
        Settings.SaveDeferred();
    }

    public void SetCps(ChannelId id, int v) { Engine.SetCps(id, v); Cfg(id).Cps = Engine.GetCps(id); Settings.SaveDeferred(); }
    public void SetHold(ChannelId id, int v) { Engine.SetHold(id, v); Cfg(id).Hold = Engine.GetHold(id); Settings.SaveDeferred(); }
    public void SetVariance(ChannelId id, int v) { Engine.SetVariance(id, v); Cfg(id).Variance = Engine.GetVariance(id); Settings.SaveDeferred(); }

    // ── binding capture ──────────────────────────────────────────────────────
    public CaptureTarget CaptureMode => (CaptureTarget)_capture;

    public void BeginCapture(CaptureTarget target)
    {
        _capture = (int)target;
        Dispatch(() => Changed?.Invoke());
    }

    public void CancelCapture()
    {
        if (_capture == (int)CaptureTarget.None) return;
        _capture = (int)CaptureTarget.None;
        Dispatch(() => Changed?.Invoke());
    }

    // ── the hot path: called on the raw-input thread ─────────────────────────
    private void OnTrigger(BindKind kind, ushort vk, bool down)
    {
        int cap = _capture;
        if (cap != (int)CaptureTarget.None)
        {
            if (!down) return;
            if (kind == BindKind.Key && HotkeyBinding.IsRejectedAsTrigger(vk)) return;
            _capture = (int)CaptureTarget.None;
            var target = (CaptureTarget)cap;
            Dispatch(() => CompleteCapture(target, kind, vk));
            return;
        }

        for (int i = 0; i < 3; i++)
        {
            if (!_enabled[i]) continue;
            var t = _triggers[i];
            if (t.Kind == BindKind.None || !t.Matches(kind, vk)) continue;

            var id = (ChannelId)i;
            if (_toggle[i])
            {
                if (down) Engine.Toggle(id);
            }
            else
            {
                if (down && !_held[i]) { _held[i] = true; Engine.Start(id); }
                else if (!down && _held[i]) { _held[i] = false; Engine.Stop(id); }
            }
        }
    }

    private void CompleteCapture(CaptureTarget target, BindKind kind, ushort vk)
    {
        if (kind == BindKind.Key && vk == 0x1B) // Escape cancels
        {
            Changed?.Invoke();
            return;
        }

        if (target == CaptureTarget.SendKey)
        {
            if (kind != BindKind.Key) { Changed?.Invoke(); return; }
            Engine.SetSendKey(vk);
            Settings.SendKey = vk;
        }
        else
        {
            var id = target switch
            {
                CaptureTarget.TriggerLeft => ChannelId.Left,
                CaptureTarget.TriggerRight => ChannelId.Right,
                _ => ChannelId.Key
            };
            var binding = kind == BindKind.Key ? HotkeyBinding.FromKey(vk) : new HotkeyBinding(kind, 0);

            // a trigger can only drive one channel
            for (int i = 0; i < 3; i++)
                if (i != (int)id && _triggers[i].Equals(binding))
                {
                    _triggers[i] = HotkeyBinding.None;
                    Cfg((ChannelId)i).Trigger = HotkeyBinding.None.Serialize();
                }

            _triggers[(int)id] = binding;
            _held[(int)id] = false;
            Cfg(id).Trigger = binding.Serialize();
        }

        Settings.SaveDeferred();
        Changed?.Invoke();
    }

    // ── misc ─────────────────────────────────────────────────────────────────
    public bool RawInputHealthy => _listener.IsHealthy;

    private static void Dispatch(Action a)
    {
        var app = Application.Current;
        if (app is null) return;
        if (app.Dispatcher.CheckAccess()) a();
        else app.Dispatcher.BeginInvoke(a);
    }

    public void Dispose()
    {
        Engine.StopAll();
        _listener.Dispose();
        Engine.Dispose();
        Settings.SaveNow();
    }
}
