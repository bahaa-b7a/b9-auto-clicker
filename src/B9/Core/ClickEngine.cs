using System.Diagnostics;

namespace B9.Core;

public enum ChannelId { Left = 0, Right = 1, Key = 2 }

public enum TriggerMode { Hold = 0, Toggle = 1 }

/// <summary>
/// Single scheduler thread driving all three channels off one QPC clock.
///
/// Design notes (this is where B8 was wrong):
///  - The thread is created ONCE at startup and parks on a kernel event when
///    nothing is running (0% CPU, ~15 us wake latency). B8 spawned a thread and
///    called timeBeginPeriod from inside a low-level hook callback.
///  - No allocation, no LINQ, no closures, no logging inside the loop.
///  - Deadlines are absolute (cycleStart + n * cycle), so error never accumulates.
///  - The engine never touches the UI. The UI polls counters instead.
/// </summary>
public sealed class ClickEngine : IDisposable
{
    private const int ReqNone = 0, ReqStart = 1, ReqStop = 2, ReqToggle = 3;

    internal sealed class Channel
    {
        public readonly ChannelId Id;

        // ── config (written by UI thread, read by engine thread) ──
        private int _cps = 10, _holdPct = 50, _variancePct;
        private int _sendVk = 0x20;   // VK_SPACE, key channel only
        private int _sendScan;
        private int _sendExtended;

        public int Cps { get => Volatile.Read(ref _cps); set => Volatile.Write(ref _cps, Math.Clamp(value, 1, MaxCps)); }
        public int HoldPercent { get => Volatile.Read(ref _holdPct); set => Volatile.Write(ref _holdPct, Math.Clamp(value, 1, 99)); }
        public int VariancePercent { get => Volatile.Read(ref _variancePct); set => Volatile.Write(ref _variancePct, Math.Clamp(value, 0, 50)); }

        public int SendVk
        {
            get => Volatile.Read(ref _sendVk);
            set
            {
                ushort vk = (ushort)Math.Clamp(value, 1, 254);
                Volatile.Write(ref _sendScan, InputSender.ScanCodeOf(vk));
                Volatile.Write(ref _sendExtended, InputSender.IsExtendedKey(vk) ? 1 : 0);
                Volatile.Write(ref _sendVk, vk);
            }
        }

        // ── cross-thread signalling ──
        private int _request;
        private int _active;
        private long _clicks;

        // ── rate measurement ──
        // The UI used to divide a click counter by a ~180 ms sampling window. At 22 cps
        // that is 3.96 clicks per window, so samples alternated between 3 and 4 and the
        // reading flickered between 16.7 and 22.2 — a quantisation artefact, not a real
        // rate drop. Timestamps of the actual click events give an exact answer instead.
        private const int RateSlots = 128;
        private readonly long[] _stamps = new long[RateSlots];
        private int _stampHead;

        public bool IsActive => Volatile.Read(ref _active) != 0;
        public long Clicks => Interlocked.Read(ref _clicks);

        public void Post(int req) => Interlocked.Exchange(ref _request, req);
        internal int TakeRequest() => Interlocked.Exchange(ref _request, ReqNone);
        internal void SetActive(bool v) => Volatile.Write(ref _active, v ? 1 : 0);
        internal void CountClick(long ts)
        {
            int h = _stampHead;
            _stamps[h & (RateSlots - 1)] = ts;
            Volatile.Write(ref _stampHead, h + 1);
            Interlocked.Increment(ref _clicks);
        }

        /// <summary>
        /// Clicks per second derived from real event timestamps inside the last
        /// <paramref name="windowTicks"/>. Safe to call from the UI thread while the
        /// engine writes: 64-bit reads are atomic and a torn sample would only be stale.
        /// </summary>
        public double RateOver(long now, long windowTicks)
        {
            int head = Volatile.Read(ref _stampHead);
            if (head < 2) return 0;

            long newest = Volatile.Read(ref _stamps[(head - 1) & (RateSlots - 1)]);
            if (newest <= 0 || now - newest > windowTicks) return 0;

            int max = Math.Min(head, RateSlots);
            long oldest = newest;
            int used = 1;

            for (int i = 2; i <= max; i++)
            {
                long t = Volatile.Read(ref _stamps[(head - i) & (RateSlots - 1)]);
                if (t <= 0 || now - t > windowTicks) break;
                oldest = t;
                used = i;
            }

            if (used < 2) return 0;
            long span = newest - oldest;
            return span <= 0 ? 0 : (used - 1) * (double)Stopwatch.Frequency / span;
        }

        // ── engine-thread only ──
        internal bool IsDown;
        internal long CycleStart;
        internal long NextTs;
        internal long CycleTicks;
        internal long HoldTicks;
        internal uint Rng;

        public Channel(ChannelId id)
        {
            Id = id;
            Rng = (uint)(Environment.TickCount * 2654435761u + (uint)id * 2246822519u) | 1u;
        }

        internal void SendDown()
        {
            switch (Id)
            {
                case ChannelId.Left: InputSender.Mouse(Native.MOUSEEVENTF_LEFTDOWN); break;
                case ChannelId.Right: InputSender.Mouse(Native.MOUSEEVENTF_RIGHTDOWN); break;
                default:
                    InputSender.Key((ushort)Volatile.Read(ref _sendVk), (ushort)Volatile.Read(ref _sendScan),
                                    Volatile.Read(ref _sendExtended) != 0, false);
                    break;
            }
        }

        internal void SendUp()
        {
            switch (Id)
            {
                case ChannelId.Left: InputSender.Mouse(Native.MOUSEEVENTF_LEFTUP); break;
                case ChannelId.Right: InputSender.Mouse(Native.MOUSEEVENTF_RIGHTUP); break;
                default:
                    InputSender.Key((ushort)Volatile.Read(ref _sendVk), (ushort)Volatile.Read(ref _sendScan),
                                    Volatile.Read(ref _sendExtended) != 0, true);
                    break;
            }
        }
    }

    public const int MaxCps = 100;

    private static readonly long TicksPerSecond = Stopwatch.Frequency;
    private static readonly long MinHoldTicks = TicksPerSecond / 2000;   // 0.5 ms floor

    // Burst = the extra clicks the multiplier injects after a real click.
    // 12 ms press / 30 ms spacing: comfortably inside the double-click window so the
    // target sees a double or triple click, slow enough that no app drops an event.
    private static readonly long BurstHoldTicks = TicksPerSecond * 12 / 1000;
    private static readonly long BurstGapTicks = TicksPerSecond * 30 / 1000;

    private readonly int[] _burstQueue = new int[2];
    private readonly int[] _burstRemaining = new int[2];
    private readonly bool[] _burstDown = new bool[2];
    private readonly long[] _burstNext = new long[2];

    private readonly Channel[] _channels =
    {
        new(ChannelId.Left), new(ChannelId.Right), new(ChannelId.Key)
    };

    private readonly AutoResetEvent _wake = new(false);
    private readonly PrecisionWaiter _waiter;
    private readonly Thread _thread;
    private volatile bool _stop;
    private bool _periodRaised;

    private long _worstJitterTicks;

    public bool HighResolutionTimers => _waiter.IsHighResolution;
    public long WorstJitterMicroseconds => Volatile.Read(ref _worstJitterTicks) * 1_000_000L / TicksPerSecond;
    public long SendFailures => InputSender.Failures;

    internal Channel this[ChannelId id] => _channels[(int)id];

    public ClickEngine()
    {
        _waiter = new PrecisionWaiter(_wake.SafeWaitHandle.DangerousGetHandle());

        _thread = new Thread(Loop)
        {
            IsBackground = true,
            Name = "B9.Engine",
            Priority = ThreadPriority.Highest
        };
        _thread.Start();
    }

    // ── public surface ───────────────────────────────────────────────────────
    public bool IsActive(ChannelId id) => _channels[(int)id].IsActive;
    public long Clicks(ChannelId id) => _channels[(int)id].Clicks;

    /// <summary>True clicks per second over the last second, from event timestamps.</summary>
    public double MeasuredRate(ChannelId id)
        => _channels[(int)id].RateOver(Stopwatch.GetTimestamp(), TicksPerSecond);

    public double MeasuredRateTotal()
    {
        long now = Stopwatch.GetTimestamp();
        return _channels[0].RateOver(now, TicksPerSecond)
             + _channels[1].RateOver(now, TicksPerSecond)
             + _channels[2].RateOver(now, TicksPerSecond);
    }
    public bool AnyActive => _channels[0].IsActive || _channels[1].IsActive || _channels[2].IsActive;

    public int GetCps(ChannelId id) => _channels[(int)id].Cps;
    public void SetCps(ChannelId id, int v) => _channels[(int)id].Cps = v;
    public int GetHold(ChannelId id) => _channels[(int)id].HoldPercent;
    public void SetHold(ChannelId id, int v) => _channels[(int)id].HoldPercent = v;
    public int GetVariance(ChannelId id) => _channels[(int)id].VariancePercent;
    public void SetVariance(ChannelId id, int v) => _channels[(int)id].VariancePercent = v;
    public int GetSendKey() => _channels[(int)ChannelId.Key].SendVk;
    public void SetSendKey(int vk) => _channels[(int)ChannelId.Key].SendVk = vk;

    public void ResetJitter() => Volatile.Write(ref _worstJitterTicks, 0);

    public void Start(ChannelId id) { _channels[(int)id].Post(ReqStart); _wake.Set(); }
    public void Stop(ChannelId id) { _channels[(int)id].Post(ReqStop); _wake.Set(); }
    public void Toggle(ChannelId id) { _channels[(int)id].Post(ReqToggle); _wake.Set(); }

    public void StopAll()
    {
        for (int i = 0; i < _channels.Length; i++) _channels[i].Post(ReqStop);
        for (int i = 0; i < 2; i++) Interlocked.Exchange(ref _burstQueue[i], 0);
        _wake.Set();
    }

    /// <summary>
    /// Queue <paramref name="clicks"/> extra clicks on a mouse channel. Called from the
    /// raw-input thread; it only bumps a counter and signals, so the caller never blocks.
    /// </summary>
    public void QueueBurst(ChannelId id, int clicks)
    {
        if (clicks <= 0 || id == ChannelId.Key) return;
        int i = (int)id;
        if (_channels[i].IsActive) return;   // auto-repeat owns the button right now
        Interlocked.Add(ref _burstQueue[i], Math.Min(clicks, 8));
        _wake.Set();
    }

    public bool BurstPending => Volatile.Read(ref _burstRemaining[0]) > 0 || Volatile.Read(ref _burstRemaining[1]) > 0;

    // ── engine thread ────────────────────────────────────────────────────────
    private void Loop()
    {
        Warmup();

        while (!_stop)
        {
            bool anyActive = ApplyRequests();

            long now = Stopwatch.GetTimestamp();
            long earliest = long.MaxValue;

            for (int i = 0; i < _channels.Length; i++)
            {
                var c = _channels[i];
                if (!c.IsActive) continue;

                int guard = 0;
                while (c.IsActive && c.NextTs <= now && guard++ < 8)
                {
                    Advance(c, now);
                    now = Stopwatch.GetTimestamp();
                }

                if (c.IsActive && c.NextTs < earliest) earliest = c.NextTs;
            }

            now = ServiceBursts(now, ref earliest);

            if (earliest == long.MaxValue)
            {
                LowerTimerResolution();
                _wake.WaitOne();
                continue;
            }

            RaiseTimerResolution();
            _waiter.WaitUntil(earliest);
            _ = anyActive;
        }

        ReleaseAll();
        LowerTimerResolution();
    }

    /// <summary>Returns true if at least one channel is active after processing.</summary>
    private bool ApplyRequests()
    {
        bool any = false;
        for (int i = 0; i < _channels.Length; i++)
        {
            var c = _channels[i];
            int req = c.TakeRequest();

            if (req == ReqToggle) req = c.IsActive ? ReqStop : ReqStart;

            if (req == ReqStart && !c.IsActive)
            {
                long now = Stopwatch.GetTimestamp();
                PlanCycle(c, now);
                c.IsDown = false;
                c.NextTs = now;
                c.SetActive(true);
            }
            else if (req == ReqStop && c.IsActive)
            {
                if (c.IsDown) { c.SendUp(); c.IsDown = false; }
                c.SetActive(false);
            }

            any |= c.IsActive;
        }
        return any;
    }

    private void Advance(Channel c, long now)
    {
        if (!c.IsDown)
        {
            long late = now - c.NextTs;
            if (late > Volatile.Read(ref _worstJitterTicks)) Volatile.Write(ref _worstJitterTicks, late);

            c.SendDown();
            c.IsDown = true;
            c.NextTs = c.CycleStart + c.HoldTicks;
        }
        else
        {
            c.SendUp();
            c.IsDown = false;
            c.CountClick(now);

            c.CycleStart += c.CycleTicks;
            PlanCycle(c, c.CycleStart);

            // resync if we fell more than four cycles behind (sleep/resume, stall)
            if (now - c.CycleStart > c.CycleTicks * 4) c.CycleStart = now;
            c.NextTs = c.CycleStart;
        }
    }

    private static void PlanCycle(Channel c, long cycleStart)
    {
        c.CycleStart = cycleStart;

        long baseCycle = TicksPerSecond / Math.Max(1, c.Cps);
        int variance = c.VariancePercent;

        if (variance > 0)
        {
            double f1 = 1.0 + (NextUnit(c) * 2.0 - 1.0) * (variance / 100.0);
            baseCycle = (long)(baseCycle * f1);
        }
        if (baseCycle < TicksPerSecond / 1000) baseCycle = TicksPerSecond / 1000; // 1000 cps ceiling guard

        long hold = baseCycle * c.HoldPercent / 100;
        if (variance > 0)
        {
            double f2 = 1.0 + (NextUnit(c) * 2.0 - 1.0) * (variance / 200.0);
            hold = (long)(hold * f2);
        }

        long maxHold = baseCycle - MinHoldTicks;
        if (maxHold < MinHoldTicks) maxHold = baseCycle / 2;
        if (hold < MinHoldTicks) hold = MinHoldTicks;
        if (hold > maxHold) hold = maxHold;

        c.CycleTicks = baseCycle;
        c.HoldTicks = hold;
    }

    /// <summary>xorshift32 — deterministic, allocation-free, ~1 ns.</summary>
    private static double NextUnit(Channel c)
    {
        uint x = c.Rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        c.Rng = x;
        return (x >> 8) * (1.0 / 16777216.0);
    }

    private void RaiseTimerResolution()
    {
        if (_periodRaised) return;
        Native.timeBeginPeriod(1);
        _periodRaised = true;
    }

    private void LowerTimerResolution()
    {
        if (!_periodRaised) return;
        Native.timeEndPeriod(1);
        _periodRaised = false;
    }

    /// <summary>Drives the multiplier's extra clicks on the same clock as everything else.</summary>
    private long ServiceBursts(long now, ref long earliest)
    {
        for (int i = 0; i < 2; i++)
        {
            int add = Interlocked.Exchange(ref _burstQueue[i], 0);
            if (add > 0)
            {
                if (_burstRemaining[i] == 0 && !_burstDown[i]) _burstNext[i] = now;
                Volatile.Write(ref _burstRemaining[i], _burstRemaining[i] + add);
            }

            if (_burstRemaining[i] == 0 && !_burstDown[i]) continue;

            // If auto-repeat took the button over mid-burst, abandon it cleanly.
            if (_channels[i].IsActive)
            {
                if (_burstDown[i]) { _channels[i].SendUp(); _burstDown[i] = false; }
                Volatile.Write(ref _burstRemaining[i], 0);
                continue;
            }

            int guard = 0;
            while ((_burstRemaining[i] > 0 || _burstDown[i]) && _burstNext[i] <= now && guard++ < 8)
            {
                var c = _channels[i];
                if (!_burstDown[i])
                {
                    c.SendDown();
                    _burstDown[i] = true;
                    _burstNext[i] = now + BurstHoldTicks;
                }
                else
                {
                    c.SendUp();
                    _burstDown[i] = false;
                    Volatile.Write(ref _burstRemaining[i], _burstRemaining[i] - 1);
                    c.CountClick(now);
                    _burstNext[i] = now + BurstGapTicks;
                }
                now = Stopwatch.GetTimestamp();
            }

            if ((_burstRemaining[i] > 0 || _burstDown[i]) && _burstNext[i] < earliest)
                earliest = _burstNext[i];
        }
        return now;
    }

    private void ReleaseAll()
    {
        for (int i = 0; i < 2; i++)
        {
            if (_burstDown[i]) { _channels[i].SendUp(); _burstDown[i] = false; }
            Volatile.Write(ref _burstRemaining[i], 0);
        }

        for (int i = 0; i < _channels.Length; i++)
        {
            var c = _channels[i];
            if (c.IsDown) { c.SendUp(); c.IsDown = false; }
            c.SetActive(false);
        }
    }

    /// <summary>Force-JIT the hot path so the first real click is not a cold start.</summary>
    private void Warmup()
    {
        var c = _channels[0];
        long now = Stopwatch.GetTimestamp();
        for (int i = 0; i < 32; i++)
        {
            PlanCycle(c, now);
            _ = NextUnit(c);
        }
        _waiter.WaitUntil(Stopwatch.GetTimestamp() + TicksPerSecond / 5000);
        c.CycleStart = 0;
        c.NextTs = 0;
    }

    public void Dispose()
    {
        _stop = true;
        StopAll();
        _wake.Set();
        _thread.Join(1500);
        _waiter.Dispose();
        _wake.Dispose();
    }
}
