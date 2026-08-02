using System.Runtime;
using System.Windows;
using B9.Core;
using B9.Services;

namespace B9;

public partial class App : Application
{
    private static Mutex? _single;

    public AppController Controller { get; private set; } = null!;
    public MainWindow? MainWnd { get; private set; }
    public MiniWindow? Mini { get; private set; }
    private TrayIcon? _tray;

    public static App Me => (App)Current;

    public bool IsShuttingDown { get; private set; }

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        _single = new Mutex(true, @"Global\ProjectB9.SingleInstance", out bool created);
        if (!created)
        {
            MessageBox.Show("Project B9 is already running.", "Project B9",
                MessageBoxButton.OK, MessageBoxImage.Information);
            Shutdown();
            return;
        }

        // Keeps gen2 collections from introducing millisecond-scale pauses while clicking.
        GCSettings.LatencyMode = GCLatencyMode.SustainedLowLatency;

        DispatcherUnhandledException += (_, args) =>
        {
            Log.Error("Dispatcher", args.Exception);
            args.Handled = true;
            MessageBox.Show("Unexpected error:\n\n" + args.Exception.Message +
                            "\n\nLogged to %AppData%\\B9\\b9.log", "Project B9",
                            MessageBoxButton.OK, MessageBoxImage.Warning);
        };
        AppDomain.CurrentDomain.UnhandledException += (_, args) =>
        {
            if (args.ExceptionObject is Exception ex) Log.Error("AppDomain", ex);
        };

        Controller = new AppController();

        MainWnd = new MainWindow(Controller);
        Mini = new MiniWindow(Controller);
        _tray = new TrayIcon(Controller);

        if (Controller.Settings.StartInMini) ShowMini();
        else MainWnd.Show();
    }

    public void ShowMini()
    {
        MainWnd?.Hide();
        Mini?.ShowMini();
        Controller.Settings.StartInMini = true;
        Controller.Settings.SaveDeferred();
    }

    public void ShowMain()
    {
        Mini?.HideMini();
        if (MainWnd is null) return;
        MainWnd.Show();
        MainWnd.WindowState = WindowState.Normal;
        MainWnd.Activate();
        Controller.Settings.StartInMini = false;
        Controller.Settings.SaveDeferred();
    }

    public void ExitApp()
    {
        if (IsShuttingDown) return;
        IsShuttingDown = true;

        Controller.Engine.StopAll();
        _tray?.Dispose();
        Mini?.ForceClose();
        MainWnd?.CloseForReal();
        Controller.Dispose();
        Shutdown();
    }

    protected override void OnExit(ExitEventArgs e)
    {
        _single?.Dispose();
        base.OnExit(e);
    }
}
