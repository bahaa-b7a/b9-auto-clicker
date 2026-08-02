using System.Diagnostics;

namespace B9.Core;

/// <summary>
/// Sleeps until a QPC deadline with sub-millisecond accuracy.
///
/// Strategy: a high-resolution waitable timer (Win10 1803+, ~0.5 ms granularity)
/// covers everything except the final <see cref="SpinMarginUs"/> microseconds,
/// which are burned in a tight SpinWait. The wait can be interrupted instantly
/// by an external event handle (used when a hotkey fires mid-wait), so reacting
/// to a keypress never costs more than the spin margin.
/// </summary>
internal sealed class PrecisionWaiter : IDisposable
{
    /// <summary>Final stretch spent spinning. 500 us keeps jitter well under 0.1 ms.</summary>
    private const double SpinMarginUs = 500.0;

    private readonly IntPtr _timer;
    private readonly IntPtr[] _handles = new IntPtr[2];
    private readonly long _spinMargin;
    private readonly bool _highRes;
    private bool _disposed;

    public bool IsHighResolution => _highRes;

    public PrecisionWaiter(IntPtr wakeHandle)
    {
        _timer = Native.CreateWaitableTimerExW(IntPtr.Zero, null,
            Native.CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, Native.TIMER_ALL_ACCESS);

        _highRes = _timer != IntPtr.Zero;
        if (!_highRes)
            _timer = Native.CreateWaitableTimerExW(IntPtr.Zero, null, 0, Native.TIMER_ALL_ACCESS);

        _handles[0] = _timer;
        _handles[1] = wakeHandle;
        _spinMargin = (long)(Stopwatch.Frequency * (SpinMarginUs / 1_000_000.0));
    }

    /// <summary>
    /// Blocks until <paramref name="targetTs"/> (a Stopwatch timestamp).
    /// Returns true if the wait was cut short by the wake handle.
    /// </summary>
    public bool WaitUntil(long targetTs)
    {
        if (_timer != IntPtr.Zero)
        {
            long remaining = targetTs - Stopwatch.GetTimestamp() - _spinMargin;
            if (remaining > 0)
            {
                // negative due time == relative, in 100 ns units
                long due = -(remaining * 10_000_000L / Stopwatch.Frequency);
                if (due < 0 && Native.SetWaitableTimer(_timer, ref due, 0, IntPtr.Zero, IntPtr.Zero, false))
                {
                    uint r = Native.WaitForMultipleObjects(2, _handles, false, Native.INFINITE);
                    if (r == Native.WAIT_OBJECT_0 + 1)
                    {
                        Native.CancelWaitableTimer(_timer);
                        return true;
                    }
                }
            }
        }

        while (Stopwatch.GetTimestamp() < targetTs)
            Thread.SpinWait(24);

        return false;
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        if (_timer != IntPtr.Zero)
        {
            Native.CancelWaitableTimer(_timer);
            Native.CloseHandle(_timer);
        }
    }
}
