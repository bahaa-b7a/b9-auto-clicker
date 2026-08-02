using System.Windows;
using System.Windows.Media;
using System.Windows.Threading;
using B9.Core;

namespace B9;

public partial class MainWindow : Window
{
    private readonly AppController _c;
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(180) };
    private bool _reallyClosing;

    public MainWindow(AppController controller)
    {
        _c = controller;
        InitializeComponent();

        CardLeft.Attach(_c, ChannelId.Left, (Brush)FindResource("Cyan"), "LEFT CLICK", false);
        CardRight.Attach(_c, ChannelId.Right, (Brush)FindResource("Pink"), "RIGHT CLICK", false);
        CardKey.Attach(_c, ChannelId.Key, (Brush)FindResource("Amber"), "KEY PRESS", true);

        MultLeft.Attach(_c, true, (Brush)FindResource("Cyan"), "LEFT BUTTON");
        MultRight.Attach(_c, false, (Brush)FindResource("Pink"), "RIGHT BUTTON");

        TabRepeat.Checked += (_, _) => ShowPage(true);
        TabMultiply.Checked += (_, _) => ShowPage(false);

        ChkTop.IsChecked = _c.Settings.AlwaysOnTop;
        Topmost = _c.Settings.AlwaysOnTop;
        ChkTop.Checked += (_, _) => SetTopmost(true);
        ChkTop.Unchecked += (_, _) => SetTopmost(false);

        BtnMini.Click += (_, _) => App.Me.ShowMini();
        BtnTray.Click += (_, _) => Hide();
        BtnClose.Click += (_, _) => App.Me.ExitApp();

        _c.Changed += OnControllerChanged;
        _c.Fault += OnFault;

        RestorePosition();

        _timer.Tick += (_, _) => Tick();
        _timer.Start();

        Loaded += (_, _) => Tick();
    }

    private void ShowPage(bool repeat)
    {
        PageRepeat.Visibility = repeat ? Visibility.Visible : Visibility.Collapsed;
        PageMultiply.Visibility = repeat ? Visibility.Collapsed : Visibility.Visible;
    }

    private void SetTopmost(bool v)
    {
        Topmost = v;
        _c.Settings.AlwaysOnTop = v;
        _c.Settings.SaveDeferred();
    }

    private void OnControllerChanged()
    {
        CardLeft.UpdateBindingLabels();
        CardRight.UpdateBindingLabels();
        CardKey.UpdateBindingLabels();
    }

    private void OnFault(string message) => TxtDiag.Text = "⚠ " + message;

    private void Tick()
    {
        CardLeft.Tick();
        CardRight.Tick();
        CardKey.Tick();
        MultLeft.Tick();
        MultRight.Tick();

        var e = _c.Engine;
        bool any = e.AnyActive;
        bool armed = _c.Multiplier.IsArmed(true) || _c.Multiplier.IsArmed(false);
        bool multOn = _c.Multiplier.GetEnabled(true) || _c.Multiplier.GetEnabled(false);

        if (any)
        {
            Brush b = e.IsActive(ChannelId.Left) ? (Brush)FindResource("Cyan")
                    : e.IsActive(ChannelId.Right) ? (Brush)FindResource("Pink")
                    : (Brush)FindResource("Amber");
            StatusDot.Fill = b;
            TxtStatus.Foreground = b;
            TxtStatus.Text = "RUNNING";
        }
        else
        {
            StatusDot.Fill = multOn ? (Brush)FindResource("Amber") : (Brush)FindResource("Dim");
            TxtStatus.Foreground = multOn ? (Brush)FindResource("Amber") : (Brush)FindResource("Dim");
            TxtStatus.Text = _c.CaptureMode != CaptureTarget.None ? "WAITING FOR INPUT…"
                           : armed ? "MULTIPLIER ARMED"
                           : multOn ? "MULTIPLIER ON"
                           : "IDLE";
        }

        if (_c.FaultMessage is null)
        {
            TxtDiag.Text = string.Format(
                "input: {0} · timer: {1} · worst jitter: {2:0.00} ms · send errors: {3}",
                _c.RawInputHealthy ? "raw" : "unavailable",
                e.HighResolutionTimers ? "high-res" : "legacy",
                e.WorstJitterMicroseconds / 1000.0,
                e.SendFailures);
        }
    }

    private void RestorePosition()
    {
        var s = _c.Settings;
        if (s.WindowX >= 0 && s.WindowY >= 0)
        {
            var wa = SystemParameters.WorkArea;
            if (s.WindowX < wa.Right - 60 && s.WindowY < wa.Bottom - 60)
            {
                WindowStartupLocation = WindowStartupLocation.Manual;
                Left = s.WindowX;
                Top = s.WindowY;
            }
        }
    }

    protected override void OnLocationChanged(EventArgs e)
    {
        base.OnLocationChanged(e);
        if (!IsLoaded || WindowState != WindowState.Normal) return;
        _c.Settings.WindowX = Left;
        _c.Settings.WindowY = Top;
        _c.Settings.SaveDeferred();
    }

    public void CloseForReal()
    {
        _reallyClosing = true;
        _timer.Stop();
        Close();
    }

    protected override void OnClosing(System.ComponentModel.CancelEventArgs e)
    {
        if (!_reallyClosing)
        {
            e.Cancel = true;
            Hide();
            return;
        }
        _c.Changed -= OnControllerChanged;
        _c.Fault -= OnFault;
        base.OnClosing(e);
    }
}
