//! Trigger descriptor: any keyboard key, or Mouse 3 / 4 / 5. No chords by design.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BindKind {
    #[default]
    None = 0,
    Key = 1,
    MouseMiddle = 2,
    MouseX1 = 3,
    MouseX2 = 4,
}

impl BindKind {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => BindKind::Key,
            2 => BindKind::MouseMiddle,
            3 => BindKind::MouseX1,
            4 => BindKind::MouseX2,
            _ => BindKind::None,
        }
    }
}

/// Immutable, value-compared. Serialised as the C# version did: "K:117", "M:4", "N:0".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Binding {
    pub kind: BindKind,
    pub vk: u16,
}

impl Binding {
    pub const NONE: Binding = Binding { kind: BindKind::None, vk: 0 };

    pub fn new(kind: BindKind, vk: u16) -> Self {
        Self { kind, vk: if kind == BindKind::Key { vk } else { 0 } }
    }
    pub fn key(vk: u16) -> Self {
        Self::new(BindKind::Key, vk)
    }

    /// One word for an atomic slot read by the raw-input thread.
    pub fn pack(self) -> u32 {
        (self.kind as u32) << 16 | self.vk as u32
    }
    pub fn unpack(v: u32) -> Self {
        Self::new(BindKind::from_u8((v >> 16) as u8), (v & 0xFFFF) as u16)
    }

    #[inline]
    pub fn matches(self, kind: BindKind, vk: u16) -> bool {
        kind == self.kind && (kind != BindKind::Key || vk == self.vk)
    }

    pub fn serialize_str(self) -> String {
        match self.kind {
            BindKind::Key => format!("K:{}", self.vk),
            BindKind::MouseMiddle => "M:3".into(),
            BindKind::MouseX1 => "M:4".into(),
            BindKind::MouseX2 => "M:5".into(),
            BindKind::None => "N:0".into(),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let (k, v) = s.split_once(':')?;
        let v: i32 = v.trim().parse().ok()?;
        match k.trim() {
            "K" if v > 0 && v < 256 => Some(Self::key(v as u16)),
            "M" => match v {
                3 => Some(Self::new(BindKind::MouseMiddle, 0)),
                4 => Some(Self::new(BindKind::MouseX1, 0)),
                5 => Some(Self::new(BindKind::MouseX2, 0)),
                _ => None,
            },
            "N" => Some(Self::NONE),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        match self.kind {
            BindKind::Key => key_name(self.vk),
            BindKind::MouseMiddle => "Mouse 3".into(),
            BindKind::MouseX1 => "Mouse 4".into(),
            BindKind::MouseX2 => "Mouse 5".into(),
            BindKind::None => "—".into(),
        }
    }
}

impl From<Binding> for String {
    fn from(b: Binding) -> String {
        b.serialize_str()
    }
}

impl TryFrom<String> for Binding {
    type Error = String;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Binding::parse(&s).ok_or_else(|| format!("bad binding {s:?}"))
    }
}

/// Modifier keys are rejected as triggers: B9 has no chord support by design.
pub fn is_rejected_as_trigger(vk: u16) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0xA4 | 0xA5 | 0x5B | 0x5C | 0xFF)
}

pub fn key_name(vk: u16) -> String {
    let fixed = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0C => "Clear",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "PrintScreen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5D => "Menu",
        0x6A => "Num *",
        0x6B => "Num +",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        0xAD => "Mute",
        0xAE => "Vol -",
        0xAF => "Vol +",
        0xB0 => "Next track",
        0xB1 => "Prev track",
        0xB3 => "Play/Pause",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_string(),
        0x60..=0x69 => format!("Num {}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("VK {vk}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_like_the_csharp_format() {
        for s in ["K:117", "K:32", "M:3", "M:4", "M:5", "N:0"] {
            assert_eq!(Binding::parse(s).unwrap().serialize_str(), s);
        }
        assert!(Binding::parse("K:0").is_none());
        assert!(Binding::parse("M:9").is_none());
        assert!(Binding::parse("garbage").is_none());
    }

    #[test]
    fn pack_unpack_and_match() {
        let b = Binding::key(0x75);
        assert_eq!(Binding::unpack(b.pack()), b);
        assert!(b.matches(BindKind::Key, 0x75));
        assert!(!b.matches(BindKind::Key, 0x76));
        let m = Binding::new(BindKind::MouseX1, 99);
        assert_eq!(m.vk, 0);
        assert!(m.matches(BindKind::MouseX1, 0));
        assert_eq!(Binding::unpack(m.pack()), m);
    }

    #[test]
    fn names() {
        assert_eq!(key_name(0x75), "F6");
        assert_eq!(key_name(0x41), "A");
        assert_eq!(key_name(0x20), "Space");
        assert!(is_rejected_as_trigger(0xA0));
        assert!(!is_rejected_as_trigger(0x75));
    }

    #[test]
    fn serde_uses_string_form() {
        let j = serde_json::to_string(&Binding::key(118)).unwrap();
        assert_eq!(j, "\"K:118\"");
        let b: Binding = serde_json::from_str("\"M:5\"").unwrap();
        assert_eq!(b.kind, BindKind::MouseX2);
    }
}
