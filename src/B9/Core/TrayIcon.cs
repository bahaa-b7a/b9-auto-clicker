using System.Drawing;
using System.Windows.Forms;

namespace B9.Core;

/// <summary>Tray presence + quick actions. Uses the WinForms shell icon wrapper.</summary>
internal sealed class TrayIcon : IDisposable
{
    private readonly NotifyIcon _icon;
    private readonly Icon? _appIcon;
    private readonly AppController _controller;
    private readonly System.Windows.Forms.Timer _tick;
    private readonly ToolStripMenuItem _miMini;

    public TrayIcon(AppController controller)
    {
        _controller = controller;

        try { _appIcon = Icon.ExtractAssociatedIcon(Environment.ProcessPath!); }
        catch { _appIcon = SystemIcons.Application; }

        var menu = new ContextMenuStrip
        {
            BackColor = Color.FromArgb(22, 29, 39),
            ForeColor = Color.FromArgb(230, 236, 244),
            RenderMode = ToolStripRenderMode.System,
            ShowImageMargin = false
        };

        var miShow = new ToolStripMenuItem("Open B9");
        miShow.Click += (_, _) => App.Me.ShowMain();

        _miMini = new ToolStripMenuItem("Mini mode");
        _miMini.Click += (_, _) => App.Me.ShowMini();

        var miStop = new ToolStripMenuItem("Stop all channels");
        miStop.Click += (_, _) => _controller.Engine.StopAll();

        var miExit = new ToolStripMenuItem("Exit");
        miExit.Click += (_, _) => App.Me.ExitApp();

        menu.Items.Add(miShow);
        menu.Items.Add(_miMini);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(miStop);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(miExit);

        _icon = new NotifyIcon
        {
            Icon = _appIcon,
            Text = "Project B9 — idle",
            Visible = true,
            ContextMenuStrip = menu
        };
        _icon.DoubleClick += (_, _) => App.Me.ShowMain();

        _tick = new System.Windows.Forms.Timer { Interval = 700 };
        _tick.Tick += (_, _) => UpdateTooltip();
        _tick.Start();
    }

    private void UpdateTooltip()
    {
        var e = _controller.Engine;
        string s;
        if (!e.AnyActive) s = "Project B9 — idle";
        else
        {
            var parts = new List<string>(3);
            if (e.IsActive(ChannelId.Left)) parts.Add("L");
            if (e.IsActive(ChannelId.Right)) parts.Add("R");
            if (e.IsActive(ChannelId.Key)) parts.Add("K");
            s = "Project B9 — running: " + string.Join("+", parts);
        }
        if (_icon.Text != s) _icon.Text = s;
    }

    public void Dispose()
    {
        _tick.Stop();
        _tick.Dispose();
        _icon.Visible = false;
        _icon.Dispose();
        _appIcon?.Dispose();
    }
}
