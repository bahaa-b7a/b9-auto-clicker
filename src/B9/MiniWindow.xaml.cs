using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using B9.Core;

namespace B9;

/// <summary>
/// Compact always-on-top status pill.
///
/// Shows one dot per auto-repeat channel plus an × badge for the click multiplier,
/// so a glance tells you not just that something is running but which subsystem.
/// Fades to half opacity when nothing is live so it stops competing with the screen.
/// </summary>
public partial class MiniWindow : Window
{
    private const double IdleOpacity = 0.5;
    private const double LiveOpacity = 1.0;

    private readonly AppController _c;
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(200) };

    private Point _pressPoint;
    private bool _dragged;
    private bool _hovered;
    private bool _closing;
    private double _targetOpacity = IdleOpacity;
    private string _lastRateText = "";

    public MiniWindow(AppController controller)
    {
        _c = controller;
        InitializeComponent();

        MiOpen.Click += (_, _) => App.Me.ShowMain();
        MiStop.Click += (_, _) => _c.Engine.StopAll();
        MiExit.Click += (_, _) => App.Me.ExitApp();

        RootGrid.MouseLeftButtonDown += OnLeftDown;
        RootGrid.MouseMove += OnMouseMove;
        RootGrid.MouseLeftButtonUp += OnLeftUp;
        RootGrid.MouseEnter += (_, _) => { _hovered = true; ApplyOpacity(); };
        RootGrid.MouseLeave += (_, _) => { _hovered = false; ApplyOpacity(); };

        _timer.Tick += (_, _) => Tick();
    }

    public void ShowMini()
    {
        PlaceWindow();
        Show();
        Topmost = true;
        _timer.Start();
        Tick();
    }

    public void HideMini()
    {
        _timer.Stop();
        Hide();
    }

    private void PlaceWindow()
    {
        var s = _c.Settings;
        var wa = SystemParameters.WorkArea;

        if (s.MiniX >= 0 && s.MiniY >= 0 &&
            s.MiniX <= wa.Right - 24 && s.MiniY <= wa.Bottom - 24)
        {
            Left = s.MiniX;
            Top = s.MiniY;
        }
        else
        {
            Left = wa.Right - Width - 16;
            Top = wa.Bottom - Height - 16;
        }
    }

    // ── interaction ──────────────────────────────────────────────────────────
    private void OnLeftDown(object sender, MouseButtonEventArgs e)
    {
        _pressPoint = e.GetPosition(this);
        _dragged = false;
        RootGrid.CaptureMouse();
    }

    private void OnMouseMove(object sender, MouseEventArgs e)
    {
        if (e.LeftButton != MouseButtonState.Pressed || !RootGrid.IsMouseCaptured) return;

        var p = e.GetPosition(this);
        if (!_dragged && (Math.Abs(p.X - _pressPoint.X) > 3 || Math.Abs(p.Y - _pressPoint.Y) > 3))
        {
            _dragged = true;
            RootGrid.ReleaseMouseCapture();
            try { DragMove(); } catch { /* button released mid-drag */ }
            SavePosition();
        }
    }

    private void OnLeftUp(object sender, MouseButtonEventArgs e)
    {
        if (RootGrid.IsMouseCaptured) RootGrid.ReleaseMouseCapture();
        if (!_dragged) App.Me.ShowMain();
        _dragged = false;
    }

    private void SavePosition()
    {
        _c.Settings.MiniX = Left;
        _c.Settings.MiniY = Top;
        _c.Settings.SaveDeferred();
    }

    // ── state ────────────────────────────────────────────────────────────────
    private void Tick()
    {
        var e = _c.Engine;
        var m = _c.Multiplier;

        bool l = e.IsActive(ChannelId.Left);
        bool r = e.IsActive(ChannelId.Right);
        bool k = e.IsActive(ChannelId.Key);
        bool repeating = l || r || k;

        bool multOn = m.AnyEnabled;
        bool multArmed = m.AnyArmed;

        DotL.Fill = l ? (Brush)FindResource("Cyan") : (Brush)FindResource("Track");
        DotR.Fill = r ? (Brush)FindResource("Pink") : (Brush)FindResource("Track");
        DotK.Fill = k ? (Brush)FindResource("Amber") : (Brush)FindResource("Track");

        // the × badge: dark when off, dim amber when armed-but-waiting, bright when firing
        TxtMult.Foreground = multArmed ? (Brush)FindResource("Amber")
                           : multOn ? (Brush)FindResource("Dim")
                           : (Brush)FindResource("Track");
        TxtMult.Opacity = multOn ? 1.0 : 0.55;

        Brush accent = l ? (Brush)FindResource("Cyan")
                     : r ? (Brush)FindResource("Pink")
                     : k ? (Brush)FindResource("Amber")
                     : multArmed ? (Brush)FindResource("Amber")
                     : (Brush)FindResource("BorderBrushSoft");
        Shell.BorderBrush = accent;

        string text;
        if (repeating)
        {
            double rate = e.MeasuredRateTotal();
            text = rate <= 0.05 ? "· · ·" : rate.ToString("0.0") + "/s";
        }
        else if (multArmed)
        {
            double x = m.ArmedMultiplier;
            text = "×" + (Math.Abs(x - Math.Round(x)) < 0.01 ? ((int)Math.Round(x)).ToString() : x.ToString("0.0"));
        }
        else if (multOn) text = "ready";
        else text = "idle";

        if (text != _lastRateText)
        {
            _lastRateText = text;
            TxtRate.Text = text;
        }
        TxtRate.Foreground = repeating || multArmed ? (Brush)FindResource("Text") : (Brush)FindResource("Dim");

        _targetOpacity = repeating || multArmed ? LiveOpacity : IdleOpacity;
        ApplyOpacity();
    }

    private void ApplyOpacity()
    {
        double want = _hovered ? LiveOpacity : _targetOpacity;
        if (Math.Abs(Opacity - want) < 0.01) return;

        BeginAnimation(OpacityProperty, new DoubleAnimation(want, TimeSpan.FromMilliseconds(130))
        {
            FillBehavior = FillBehavior.HoldEnd
        });
    }

    protected override void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        if (!_closing && Application.Current is not null && !App.Me.IsShuttingDown)
        {
            e.Cancel = true;
            HideMini();
            return;
        }
        _timer.Stop();
        base.OnClosing(e);
    }

    internal void ForceClose()
    {
        _closing = true;
        Close();
    }
}
