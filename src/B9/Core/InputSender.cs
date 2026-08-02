using System.Runtime.CompilerServices;

namespace B9.Core;

/// <summary>
/// Zero-allocation SendInput wrapper. Every injected event carries a signature in
/// dwExtraInfo so the raw-input listener can ignore our own synthetic input
/// (this is what makes hotkey == injected-key feedback loops impossible).
/// </summary>
internal static unsafe class InputSender
{
    /// <summary>Marker stamped into dwExtraInfo / ulExtraInformation.</summary>
    public const uint Signature = 0xB9B90009;

    private static readonly IntPtr SigPtr = unchecked((IntPtr)(long)Signature);
    private static readonly int InputSize = sizeof(Native.INPUT);

    /// <summary>Incremented whenever SendInput reports a failure. Read by the UI.</summary>
    private static long _failures;
    public static long Failures => Volatile.Read(ref _failures);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Mouse(uint flags)
    {
        Native.INPUT input = default;
        input.type = Native.INPUT_MOUSE;
        input.u.mi.dwFlags = flags;
        input.u.mi.dwExtraInfo = SigPtr;

        if (Native.SendInput(1, &input, InputSize) == 0)
            Interlocked.Increment(ref _failures);
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Key(ushort vk, ushort scan, bool extended, bool up)
    {
        Native.INPUT input = default;
        input.type = Native.INPUT_KEYBOARD;
        input.u.ki.wVk = vk;
        input.u.ki.wScan = scan;
        input.u.ki.dwFlags = (extended ? Native.KEYEVENTF_EXTENDEDKEY : 0u) | (up ? Native.KEYEVENTF_KEYUP : 0u);
        input.u.ki.dwExtraInfo = SigPtr;

        if (Native.SendInput(1, &input, InputSize) == 0)
            Interlocked.Increment(ref _failures);
    }

    public static ushort ScanCodeOf(ushort vk) => (ushort)Native.MapVirtualKeyW(vk, Native.MAPVK_VK_TO_VSC);

    public static bool IsExtendedKey(ushort vk) => vk switch
    {
        0x21 or 0x22 or 0x23 or 0x24 or 0x25 or 0x26 or 0x27 or 0x28 // PgUp/PgDn/End/Home/arrows
        or 0x2D or 0x2E                                             // Insert / Delete
        or 0x6F                                                     // NumPad divide
        or 0x90                                                     // NumLock
        or 0xA3 or 0xA5                                             // RCtrl / RAlt
        => true,
        _ => false
    };
}
