//! Palette, type and egui style. Bencho-style charcoal surfaces with B9 neon accents.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0C, 0x0E);
pub const PANEL: Color32 = Color32::from_rgb(0x10, 0x12, 0x15);
pub const CARD: Color32 = Color32::from_rgb(0x15, 0x17, 0x1B);
pub const CARD_HI: Color32 = Color32::from_rgb(0x1A, 0x1D, 0x22);
pub const RAISED: Color32 = Color32::from_rgb(0x20, 0x23, 0x29);
pub const LINE: Color32 = Color32::from_rgb(0x23, 0x26, 0x2C);
pub const LINE_HI: Color32 = Color32::from_rgb(0x33, 0x37, 0x3F);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF1);
pub const DIM: Color32 = Color32::from_rgb(0x93, 0x9A, 0xA5);
/// Small caps labels (TRIGGER, RATE): between FAINT and DIM so they stay readable.
pub const LABEL: Color32 = Color32::from_rgb(0x7C, 0x83, 0x8E);
pub const FAINT: Color32 = Color32::from_rgb(0x5C, 0x63, 0x6D);
pub const GHOST: Color32 = Color32::from_rgb(0x2C, 0x30, 0x37);

pub const CYAN: Color32 = Color32::from_rgb(0x00, 0xE5, 0xC8);
pub const PINK: Color32 = Color32::from_rgb(0xFF, 0x3F, 0xB4);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x5C, 0x5C);
pub const BLUE: Color32 = Color32::from_rgb(0x4C, 0x6B, 0xFF);

/// Accent per channel: left, right, key.
pub const ACCENTS: [Color32; 3] = [CYAN, PINK, AMBER];

pub const RADIUS: u8 = 12;

pub fn ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Segoe Fluent Icons code points.
pub mod glyph {
    pub const CLOSE: &str = "\u{E8BB}";
    pub const TRAY: &str = "\u{E70D}";
    pub const PILL: &str = "\u{E944}";
    pub const ADD: &str = "\u{E710}";
    pub const DELETE: &str = "\u{E74D}";
    pub const GLOBE: &str = "\u{E774}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const TARGET: &str = "\u{E7B7}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const APPS: &str = "\u{ECAA}";
    pub const RESET: &str = "\u{E777}";
    pub const WARN: &str = "\u{E7BA}";
    pub const PIN: &str = "\u{E718}";
    pub const CHECK: &str = "\u{E73E}";
    pub const BACK: &str = "\u{E72B}";
}

fn font_file(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    std::fs::read(dir.join("Fonts").join(name)).ok()
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut data: BTreeMap<String, Arc<FontData>> = std::mem::take(&mut fonts.font_data);
    let mut load = |key: &str, files: &[&str]| -> bool {
        for f in files {
            if let Some(bytes) = font_file(f) {
                data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
                return true;
            }
        }
        false
    };
    let has_ui = load("segoe", &["segoeui.ttf"]);
    let has_semi = load("segoe-semi", &["seguisb.ttf"]);
    let has_bold = load("segoe-bold", &["segoeuib.ttf"]);
    let has_mono = load("mono", &["CascadiaMono.ttf", "consola.ttf"]);
    let has_icons = load("icons", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    let has_sym = load("symbols", &["seguisym.ttf"]);
    fonts.font_data = data;

    let mut prop: Vec<String> = Vec::new();
    if has_ui {
        prop.push("segoe".into());
    }
    prop.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    if has_sym {
        prop.push("symbols".into());
    }
    let with_fallback = |first: Option<&str>| {
        let mut v: Vec<String> = first.map(|s| vec![s.to_string()]).unwrap_or_default();
        v.extend(prop.iter().cloned());
        v
    };
    let mut mono_fam: Vec<String> = if has_mono { vec!["mono".into()] } else { Vec::new() };
    mono_fam.extend(fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default());
    if has_sym {
        mono_fam.push("symbols".into());
    }

    fonts.families.insert(FontFamily::Name("semi".into()), with_fallback(has_semi.then_some("segoe-semi")));
    fonts.families.insert(FontFamily::Name("bold".into()), with_fallback(has_bold.then_some("segoe-bold")));
    fonts.families.insert(FontFamily::Name("icons".into()), with_fallback(has_icons.then_some("icons")));
    fonts.families.insert(FontFamily::Proportional, prop.clone());
    fonts.families.insert(FontFamily::Monospace, mono_fam);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = CARD;
    v.extreme_bg_color = BG;
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = CYAN.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, CYAN);
    v.hyperlink_color = CYAN;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.hovered.bg_fill = LINE_HI;
    v.widgets.hovered.weak_bg_fill = LINE_HI;
    v.widgets.active.bg_fill = LINE_HI;
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) };
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, ui(13.5));
        s.text_styles.insert(Button, ui(13.5));
        s.text_styles.insert(Small, ui(11.5));
        s.text_styles.insert(Heading, semi(20.0));
        s.text_styles.insert(Monospace, mono(12.5));
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.interaction.selectable_labels = false;
    });
}

/// Mixes two colours in gamma space.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// The heat ramp from the heat-word reference: cold grey, blue, pink, orange, white-gold.
pub fn heat(t: f32) -> Color32 {
    const STOPS: [(f32, Color32); 5] = [
        (0.0, Color32::from_rgb(0x2A, 0x2E, 0x35)),
        (0.28, Color32::from_rgb(0x3D, 0x5A, 0xFF)),
        (0.55, Color32::from_rgb(0xFF, 0x3F, 0xB4)),
        (0.8, Color32::from_rgb(0xFF, 0x86, 0x1E)),
        (1.0, Color32::from_rgb(0xFF, 0xF0, 0xA8)),
    ];
    let t = t.clamp(0.0, 1.0);
    for w in STOPS.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            return mix(c0, c1, (t - t0) / (t1 - t0));
        }
    }
    STOPS[4].1
}

/// Same colour, but blended additively (glow) when painted.
pub fn additive(c: Color32, strength: f32) -> Color32 {
    let s = strength.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((c.r() as f32 * s) as u8, (c.g() as f32 * s) as u8, (c.b() as f32 * s) as u8, 0)
}
