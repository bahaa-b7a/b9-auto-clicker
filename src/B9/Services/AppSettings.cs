using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace B9.Services;

public sealed class ChannelSettings
{
    public int Cps { get; set; } = 12;
    public int Hold { get; set; } = 50;
    public int Variance { get; set; }
    public bool Toggle { get; set; }
    public string Trigger { get; set; } = "N:0";
    public bool Enabled { get; set; } = true;
}

public sealed class MultiplierSettings
{
    /// <summary>Off by default on purpose: a forgotten multiplier wrecks normal desktop use.</summary>
    public bool Enabled { get; set; }
    public double Multiplier { get; set; } = 2.0;
    public double ActivationCps { get; set; } = 7.0;
}

public sealed class AppSettings
{
    public ChannelSettings Left { get; set; } = new() { Trigger = "K:117" }; // F6
    public ChannelSettings Right { get; set; } = new() { Trigger = "K:118" }; // F7
    public ChannelSettings Key { get; set; } = new() { Trigger = "K:119", Enabled = false }; // F8

    /// <summary>Virtual-key the third channel injects. Default: Space.</summary>
    public int SendKey { get; set; } = 0x20;

    public MultiplierSettings LeftMultiplier { get; set; } = new();
    public MultiplierSettings RightMultiplier { get; set; } = new();

    public bool AlwaysOnTop { get; set; }
    public bool StartInMini { get; set; }
    public double MiniX { get; set; } = -1;
    public double MiniY { get; set; } = -1;
    public double WindowX { get; set; } = -1;
    public double WindowY { get; set; } = -1;

    // ── persistence ──────────────────────────────────────────────────────────
    private static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.Never
    };

    private static readonly object Gate = new();
    private System.Threading.Timer? _debounce;

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(Paths.SettingsFile))
            {
                var json = File.ReadAllText(Paths.SettingsFile);
                var s = JsonSerializer.Deserialize<AppSettings>(json, Options);
                if (s is not null) return s;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Settings.Load", ex);
        }
        return new AppSettings();
    }

    /// <summary>
    /// Coalesced save. Dragging a slider fires hundreds of change events; B8 wrote
    /// the file on every single one. This collapses them into one write.
    /// </summary>
    public void SaveDeferred()
    {
        _debounce ??= new System.Threading.Timer(_ => SaveNow(), null, Timeout.Infinite, Timeout.Infinite);
        _debounce.Change(600, Timeout.Infinite);
    }

    public void SaveNow()
    {
        try
        {
            lock (Gate)
            {
                Directory.CreateDirectory(Paths.DataDir);
                var tmp = Paths.SettingsFile + ".tmp";
                File.WriteAllText(tmp, JsonSerializer.Serialize(this, Options));
                File.Move(tmp, Paths.SettingsFile, overwrite: true);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Settings.Save", ex);
        }
    }
}

