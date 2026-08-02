using System.Windows.Controls;
using System.Windows.Media;
using B9.Core;

namespace B9;

public partial class MultiplierCard : UserControl
{
    private AppController _c = null!;
    private bool _left;
    private Brush _accent = Brushes.Gray;
    private bool _loading;
    private string _lastHint = "";

    public MultiplierCard() => InitializeComponent();

    public void Attach(AppController c, bool left, Brush accent, string title)
    {
        _c = c;
        _left = left;
        _accent = accent;

        TxtTitle.Text = title;
        SldMult.Foreground = accent;
        SldAct.Foreground = accent;

        LoadFromController();

        SldMult.ValueChanged += (_, e) =>
        {
            TxtMult.Text = Fmt(e.NewValue);
            if (_loading) return;
            _c.SetMultValue(_left, e.NewValue);
        };
        SldAct.ValueChanged += (_, e) =>
        {
            TxtAct.Text = Num(e.NewValue) + "/s";
            if (_loading) return;
            _c.SetMultActivation(_left, e.NewValue);
        };
        ChkEnabled.Checked += (_, _) => { if (!_loading) _c.SetMultEnabled(_left, true); };
        ChkEnabled.Unchecked += (_, _) => { if (!_loading) _c.SetMultEnabled(_left, false); };
    }

    /// <summary>Whole numbers stay whole; halves show one decimal.</summary>
    private static string Num(double v)
        => Math.Abs(v - Math.Round(v)) < 0.01 ? ((int)Math.Round(v)).ToString() : v.ToString("0.0");

    private static string Fmt(double v) => Num(v) + "×";

    public void LoadFromController()
    {
        _loading = true;
        try
        {
            SldMult.Value = _c.Multiplier.GetMultiplier(_left);
            SldAct.Value = _c.Multiplier.GetActivation(_left);
            TxtMult.Text = Fmt(SldMult.Value);
            TxtAct.Text = Num(SldAct.Value) + "/s";
            ChkEnabled.IsChecked = _c.Multiplier.GetEnabled(_left);
        }
        finally { _loading = false; }
    }

    public void Tick()
    {
        var m = _c.Multiplier;
        bool on = m.GetEnabled(_left);
        bool armed = m.IsArmed(_left);
        double rate = m.ManualRate(_left);

        Dot.Fill = armed ? _accent : (Brush)FindResource("Track");
        Root.BorderBrush = on ? (armed ? _accent : (Brush)FindResource("BorderBrushSoft"))
                              : (Brush)FindResource("BorderBrushSoft");

        TxtLive.Text = rate <= 0.05 ? "you 0.0/s" : "you " + rate.ToString("0.0") + "/s";
        TxtLive.Foreground = armed ? _accent : (Brush)FindResource("Dim");

        string hint;
        if (!on) hint = "off — your clicks pass through untouched";
        else if (SldMult.Value <= 1.0) hint = "multiplier is 1× — nothing is added";
        else if (armed) hint = "armed — each click becomes " + Fmt(SldMult.Value);
        else hint = "waiting — click faster than " + Num(SldAct.Value) + "/s to engage";

        if (hint != _lastHint) { _lastHint = hint; TxtHint.Text = hint; }
        TxtHint.Foreground = armed ? _accent : (Brush)FindResource("Dim");
    }
}
