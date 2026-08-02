using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using B9.Core;

namespace B9;

public partial class ChannelCard : UserControl
{
    private AppController _c = null!;
    private ChannelId _id;
    private Brush _accent = Brushes.Gray;
    private CaptureTarget _triggerTarget;
    private bool _loading;

    public ChannelCard() => InitializeComponent();

    public void Attach(AppController c, ChannelId id, Brush accent, string title, bool showSendKey)
    {
        _c = c;
        _id = id;
        _accent = accent;
        _triggerTarget = id switch
        {
            ChannelId.Left => CaptureTarget.TriggerLeft,
            ChannelId.Right => CaptureTarget.TriggerRight,
            _ => CaptureTarget.TriggerKey
        };

        TxtTitle.Text = title;
        SldCps.Foreground = accent;
        SldHold.Foreground = accent;
        SldVar.Foreground = accent;
        RowSendKey.Visibility = showSendKey ? Visibility.Visible : Visibility.Collapsed;

        string group = "mode_" + id;
        RbHold.GroupName = group;
        RbToggle.GroupName = group;

        LoadFromController();

        SldCps.ValueChanged += (_, e) =>
        {
            TxtCps.Text = ((int)e.NewValue).ToString();
            if (_loading) return;
            _c.SetCps(_id, (int)e.NewValue);
        };
        SldHold.ValueChanged += (_, e) =>
        {
            TxtHold.Text = (int)e.NewValue + "%";
            if (_loading) return;
            _c.SetHold(_id, (int)e.NewValue);
        };
        SldVar.ValueChanged += (_, e) =>
        {
            int v = (int)e.NewValue;
            TxtVar.Text = v == 0 ? "off" : "±" + v + "%";
            if (_loading) return;
            _c.SetVariance(_id, v);
        };

        RbHold.Checked += (_, _) => { if (!_loading) _c.SetToggle(_id, false); };
        RbToggle.Checked += (_, _) => { if (!_loading) _c.SetToggle(_id, true); };

        ChkEnabled.Checked += (_, _) => { if (!_loading) _c.SetEnabled(_id, true); };
        ChkEnabled.Unchecked += (_, _) => { if (!_loading) _c.SetEnabled(_id, false); };

        BtnTrigger.Click += (_, _) =>
        {
            _c.BeginCapture(_triggerTarget);
            BtnTrigger.Content = "press…";
        };
        BtnSendKey.Click += (_, _) =>
        {
            _c.BeginCapture(CaptureTarget.SendKey);
            BtnSendKey.Content = "press…";
        };
    }

    public void LoadFromController()
    {
        _loading = true;
        try
        {
            SldCps.Value = _c.Engine.GetCps(_id);
            SldHold.Value = _c.Engine.GetHold(_id);
            SldVar.Value = _c.Engine.GetVariance(_id);
            TxtCps.Text = ((int)SldCps.Value).ToString();
            TxtHold.Text = (int)SldHold.Value + "%";
            int v = (int)SldVar.Value;
            TxtVar.Text = v == 0 ? "off" : "±" + v + "%";

            bool toggle = _c.GetToggle(_id);
            RbToggle.IsChecked = toggle;
            RbHold.IsChecked = !toggle;
            ChkEnabled.IsChecked = _c.GetEnabled(_id);

            UpdateBindingLabels();
        }
        finally { _loading = false; }
    }

    public void UpdateBindingLabels()
    {
        var mode = _c.CaptureMode;
        BtnTrigger.Content = mode == _triggerTarget ? "press…" : _c.GetTrigger(_id).ToString();
        BtnTrigger.Foreground = mode == _triggerTarget ? _accent : (Brush)FindResource("Text");

        if (RowSendKey.Visibility == Visibility.Visible)
        {
            BtnSendKey.Content = mode == CaptureTarget.SendKey
                ? "press…"
                : HotkeyBinding.KeyName((ushort)_c.Engine.GetSendKey());
            BtnSendKey.Foreground = mode == CaptureTarget.SendKey ? _accent : (Brush)FindResource("Text");
        }
    }

    /// <summary>Polled from the UI timer. The engine never pushes to the UI.</summary>
    public void Tick()
    {
        bool active = _c.Engine.IsActive(_id);
        Dot.Fill = active ? _accent : (Brush)FindResource("Track");
        Root.BorderBrush = active ? _accent : (Brush)FindResource("BorderBrushSoft");

        // Exact rate from the engine's own event timestamps — no sampling quantisation.
        double rate = _c.Engine.MeasuredRate(_id);
        string text = rate <= 0.05 ? "0.0/s" : rate.ToString("0.0") + "/s";
        if (!ReferenceEquals(TxtLive.Text, text) && TxtLive.Text != text) TxtLive.Text = text;
        TxtLive.Foreground = active ? _accent : (Brush)FindResource("Dim");
    }
}
