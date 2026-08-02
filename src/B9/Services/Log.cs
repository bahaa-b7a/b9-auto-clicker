using System.IO;
namespace B9.Services;

/// <summary>
/// Deliberately dumb and deliberately never called from the engine thread.
/// Writes are serialised and rate-limited so a repeating fault cannot turn into
/// a disk-I/O storm (which is exactly what B8 did inside its click loop).
/// </summary>
internal static class Log
{
    private static readonly object Gate = new();
    private static readonly string Path = System.IO.Path.Combine(Paths.DataDir, "b9.log");
    private static DateTime _last = DateTime.MinValue;

    public static void Error(string context, Exception ex) => Write(context, ex.ToString());
    public static void Warn(string context, string message) => Write(context, message);

    private static void Write(string context, string body)
    {
        try
        {
            lock (Gate)
            {
                var now = DateTime.Now;
                if ((now - _last).TotalMilliseconds < 250) return;
                _last = now;

                Directory.CreateDirectory(Paths.DataDir);
                var fi = new FileInfo(Path);
                if (fi.Exists && fi.Length > 512 * 1024) fi.Delete();

                File.AppendAllText(Path, $"[{now:yyyy-MM-dd HH:mm:ss.fff}] [{context}] {body}{Environment.NewLine}");
            }
        }
        catch { /* logging must never throw */ }
    }
}

internal static class Paths
{
    public static readonly string DataDir = System.IO.Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "B9");

    public static readonly string SettingsFile = System.IO.Path.Combine(DataDir, "settings.json");
}

