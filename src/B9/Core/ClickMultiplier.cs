using System.Diagnostics;

namespace B9.Core;

/// <summary>
/// Turns one physical mouse click into several.
///
/// Rules, in order:
///   1. Only real hardware clicks count. Synthetic input is filtered out by the
///      dwExtraInfo signature before it ever reaches this class, so a burst can
///      never re-trigger itself and auto-repeat clicks are never multiplied.
///   2. A press longer than <see cref="DragThresholdMs"/> is a drag, not a click,
///      and is never multiplied. Without this, every window drag and every mining
///      swing in a game would fire spurious clicks.
///   3. Extra clicks are queued on release, not on press, so the target app sees a
///      complete, well-formed click before the copies arrive.
///   4. The manual rate is measured from the interval between the last two releases.
///      This is deliberately instantaneous rather than averaged: "activate at 7/s"
///      then means exactly "the gap since your previous click was under 143 ms",
///      which is something you can feel and predict.
/// </summary>
public sealed class ClickMultiplier
{
    private const double DragThresholdMs = 180;
    private const double StaleRateMs = 1500;

    public const double MinMultiplier = 1.0;
    public const double MaxMultiplier = 5.0;
    public const double MinActivation = 1.0;
    public const double MaxActivation = 10.0;

    private static readonly long TicksPerSecond = Stopwatch.Frequency;
    private static readonly long DragTicks = (long)(TicksPerSecond * DragThresholdMs / 1000.0);
    private static readonly long StaleTicks = (long)(TicksPerSecond * StaleRateMs / 1000.0);

    // index 0 = left, 1 = right
    private readonly int[] _enabled = new int[2];
    private readonly double[] _multiplier = { 2.0, 2.0 };
    private readonly double[] _activation = { 7.0, 7.0 };

    private readonly long[] _downTs = new long[2];
    private readonly long[] _lastReleaseTs = new long[2];
    private readonly long[] _rateBits = new long[2];

    private readonly ClickEngine _engine;
    private uint _rng = 0x9E3779B9;

    /// <summary>Incremented every time a burst is actually fired. UI feedback only.</summary>
    private long _fired;
    public long FiredCount => Interlocked.Read(ref _fired);

    public ClickMultiplier(ClickEngine engine) => _engine = engine;

    // ── configuration (UI thread) ────────────────────────────────────────────
    public bool GetEnabled(bool left) => Volatile.Read(ref _enabled[Ix(left)]) != 0;
    public void SetEnabled(bool left, bool v) => Volatile.Write(ref _enabled[Ix(left)], v ? 1 : 0);

    public double GetMultiplier(bool left) => Volatile.Read(ref _multiplier[Ix(left)]);
    public void SetMultiplier(bool left, double v)
        => Volatile.Write(ref _multiplier[Ix(left)], Math.Clamp(v, MinMultiplier, MaxMultiplier));

    public double GetActivation(bool left) => Volatile.Read(ref _activation[Ix(left)]);
    public void SetActivation(bool left, double v)
        => Volatile.Write(ref _activation[Ix(left)], Math.Clamp(v, MinActivation, MaxActivation));

    /// <summary>Your current manual clicking speed, or 0 if you stopped.</summary>
    public double ManualRate(bool left)
    {
        int i = Ix(left);
        long last = Volatile.Read(ref _lastReleaseTs[i]);
        if (last <= 0 || Stopwatch.GetTimestamp() - last > StaleTicks) return 0;
        return BitConverter.Int64BitsToDouble(Volatile.Read(ref _rateBits[i]));
    }

    /// <summary>True when this button is enabled and you are currently clicking fast enough.</summary>
    public bool IsArmed(bool left)
        => GetEnabled(left) && GetMultiplier(left) > 1.0 && ManualRate(left) >= GetActivation(left);

    /// <summary>True when either button has the multiplier switched on.</summary>
    public bool AnyEnabled => GetEnabled(true) || GetEnabled(false);

    /// <summary>True when either button is enabled and currently clicking fast enough.</summary>
    public bool AnyArmed => IsArmed(true) || IsArmed(false);

    /// <summary>Multiplier of whichever button is armed right now, or 0 if none.</summary>
    public double ArmedMultiplier
        => IsArmed(true) ? GetMultiplier(true) : IsArmed(false) ? GetMultiplier(false) : 0;

    // ── hot path (raw-input thread) ──────────────────────────────────────────
    public void OnMouseButton(bool left, bool down)
    {
        int i = Ix(left);
        long now = Stopwatch.GetTimestamp();

        if (down)
        {
            Volatile.Write(ref _downTs[i], now);
            return;
        }

        long downTs = Volatile.Read(ref _downTs[i]);
        Volatile.Write(ref _downTs[i], 0);

        long prev = Volatile.Read(ref _lastReleaseTs[i]);
        Volatile.Write(ref _lastReleaseTs[i], now);

        double rate = 0;
        if (prev > 0)
        {
            long delta = now - prev;
            if (delta > 0) rate = TicksPerSecond / (double)delta;
            if (rate > 200) rate = 200;          // sanity clamp
        }
        Volatile.Write(ref _rateBits[i], BitConverter.DoubleToInt64Bits(rate));

        if (Volatile.Read(ref _enabled[i]) == 0) return;
        if (downTs <= 0 || now - downTs > DragTicks) return;      // drag, not a click
        if (rate < Volatile.Read(ref _activation[i])) return;     // not clicking fast enough

        double extras = Volatile.Read(ref _multiplier[i]) - 1.0;
        if (extras <= 0.0001) return;

        int n = (int)extras;
        double frac = extras - n;
        if (frac > 0.0001 && NextUnit() < frac) n++;
        if (n <= 0) return;

        Interlocked.Increment(ref _fired);
        _engine.QueueBurst(left ? ChannelId.Left : ChannelId.Right, n);
    }

    private double NextUnit()
    {
        uint x = _rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        _rng = x;
        return (x >> 8) * (1.0 / 16777216.0);
    }

    private static int Ix(bool left) => left ? 0 : 1;
}
