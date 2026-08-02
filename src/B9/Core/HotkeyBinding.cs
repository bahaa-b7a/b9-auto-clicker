using System.Windows.Input;

namespace B9.Core;

public enum BindKind
{
    None = 0,
    Key = 1,
    MouseMiddle = 2,
    MouseX1 = 3,
    MouseX2 = 4
}

/// <summary>Immutable trigger descriptor. Value-compared, never mutated in place.</summary>
public sealed class HotkeyBinding : IEquatable<HotkeyBinding>
{
    public static readonly HotkeyBinding None = new(BindKind.None, 0);

    public BindKind Kind { get; }
    public ushort VirtualKey { get; }

    public HotkeyBinding(BindKind kind, ushort vk)
    {
        Kind = kind;
        VirtualKey = kind == BindKind.Key ? vk : (ushort)0;
    }

    public static HotkeyBinding FromKey(ushort vk) => new(BindKind.Key, vk);

    public bool Matches(BindKind kind, ushort vk)
        => kind == Kind && (kind != BindKind.Key || vk == VirtualKey);

    public bool Equals(HotkeyBinding? other)
        => other is not null && other.Kind == Kind && other.VirtualKey == VirtualKey;

    public override bool Equals(object? obj) => Equals(obj as HotkeyBinding);
    public override int GetHashCode() => ((int)Kind << 16) | VirtualKey;

    public override string ToString() => Kind switch
    {
        BindKind.Key => KeyName(VirtualKey),
        BindKind.MouseMiddle => "Mouse 3",
        BindKind.MouseX1 => "Mouse 4",
        BindKind.MouseX2 => "Mouse 5",
        _ => "—"
    };

    public string Serialize() => Kind switch
    {
        BindKind.Key => "K:" + VirtualKey,
        BindKind.MouseMiddle => "M:3",
        BindKind.MouseX1 => "M:4",
        BindKind.MouseX2 => "M:5",
        _ => "N:0"
    };

    public static HotkeyBinding Deserialize(string? s, HotkeyBinding fallback)
    {
        if (string.IsNullOrWhiteSpace(s)) return fallback;
        var parts = s.Split(':');
        if (parts.Length != 2 || !int.TryParse(parts[1], out int v)) return fallback;
        return parts[0] switch
        {
            "K" when v > 0 && v < 256 => FromKey((ushort)v),
            "M" => v switch
            {
                3 => new HotkeyBinding(BindKind.MouseMiddle, 0),
                4 => new HotkeyBinding(BindKind.MouseX1, 0),
                5 => new HotkeyBinding(BindKind.MouseX2, 0),
                _ => fallback
            },
            _ => fallback
        };
    }

    /// <summary>Modifier keys are rejected as triggers — B9 has no chord support by design.</summary>
    public static bool IsRejectedAsTrigger(ushort vk)
        => vk is 0x10 or 0x11 or 0x12 or 0xA0 or 0xA1 or 0xA2 or 0xA3 or 0xA4 or 0xA5 or 0x5B or 0x5C or 0xFF;

    public static string KeyName(ushort vk)
    {
        try
        {
            var k = KeyInterop.KeyFromVirtualKey(vk);
            if (k != System.Windows.Input.Key.None)
                return Pretty(k.ToString());
        }
        catch { /* fall through */ }
        return "VK " + vk;
    }

    private static string Pretty(string raw) => raw switch
    {
        "Space" => "Space",
        "Return" => "Enter",
        "Next" => "PageDown",
        "Prior" => "PageUp",
        "Capital" => "CapsLock",
        "OemTilde" => "`",
        "OemMinus" => "-",
        "OemPlus" => "=",
        "OemComma" => ",",
        "OemPeriod" => ".",
        "OemQuestion" => "/",
        "OemPipe" => "\\",
        "OemOpenBrackets" => "[",
        "OemCloseBrackets" => "]",
        "OemSemicolon" => ";",
        "OemQuotes" => "'",
        _ => raw.StartsWith("D", StringComparison.Ordinal) && raw.Length == 2 && char.IsDigit(raw[1])
            ? raw[1].ToString()
            : raw
    };
}
