//! The four reference effects, drawn with egui meshes and galleys:
//! * `AsciiField` and `AsciiOrb`: ascii-wake (a character field that churns where the pointer passes).
//! * `HeatWord` and `card_glow`: heat-word (dot-matrix text and dots that heat up in neon).
//! * `Spring`: the motion behind liq-toggle (see widgets.rs).

use egui::{pos2, vec2, Align2, Color32, ColorImage, Id, Mesh, Painter, Pos2, Rect, TextureHandle, TextureOptions};

use super::theme::{self, additive, heat, mix};

// ── sprites ────────────────────────────────────────────────────────────────

pub struct Sprites {
    pub dot: TextureHandle,
    pub glow: TextureHandle,
}

impl Sprites {
    pub fn new(ctx: &egui::Context) -> Self {
        let disc = |n: usize, f: &dyn Fn(f32) -> f32| {
            let mut px = Vec::with_capacity(n * n * 4);
            let c = n as f32 / 2.0;
            for y in 0..n {
                for x in 0..n {
                    let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt() / c;
                    let a = (f(d).clamp(0.0, 1.0) * 255.0) as u8;
                    px.extend_from_slice(&[255, 255, 255, a]);
                }
            }
            ColorImage::from_rgba_unmultiplied([n, n], &px)
        };
        let dot = disc(32, &|d| (1.0 - d) * 14.0);
        let glow = disc(64, &|d| (-(d * d) * 4.2).exp() * (1.0 - d).max(0.0).powf(0.35));
        Self {
            dot: ctx.load_texture("b9-dot", dot, TextureOptions::LINEAR),
            glow: ctx.load_texture("b9-glow", glow, TextureOptions::LINEAR),
        }
    }
}

const UV: Rect = Rect { min: Pos2 { x: 0.0, y: 0.0 }, max: Pos2 { x: 1.0, y: 1.0 } };

/// A batch of textured quads (dots or glows) painted as one shape.
pub struct Quads {
    mesh: Mesh,
}

impl Quads {
    pub fn new(tex: &TextureHandle) -> Self {
        Self { mesh: Mesh::with_texture(tex.id()) }
    }
    #[inline]
    pub fn add(&mut self, center: Pos2, radius: f32, color: Color32) {
        if radius <= 0.05 || color == Color32::TRANSPARENT {
            return;
        }
        self.mesh.add_rect_with_uv(Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0)), UV, color);
    }
    pub fn paint(self, painter: &Painter) {
        if !self.mesh.is_empty() {
            painter.add(egui::Shape::mesh(self.mesh));
        }
    }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn smooth_noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi);
    let b = hash(xi + 1, yi);
    let c = hash(xi, yi + 1);
    let d = hash(xi + 1, yi + 1);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

// ── ascii-wake: the background field ───────────────────────────────────────

const FIELD_RAMP: &[char] = &[' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
const CELL: egui::Vec2 = egui::Vec2 { x: 9.0, y: 15.0 };

struct Ripple {
    at: Pos2,
    born: f64,
    color: Color32,
}

pub struct AsciiField {
    cols: usize,
    rows: usize,
    origin: Pos2,
    heat: Vec<f32>,
    tint: Vec<Color32>,
    base: Vec<f32>,
    last_ptr: Option<Pos2>,
    ripples: Vec<Ripple>,
}

impl AsciiField {
    pub fn new() -> Self {
        Self {
            cols: 0,
            rows: 0,
            origin: Pos2::ZERO,
            heat: Vec::new(),
            tint: Vec::new(),
            base: Vec::new(),
            last_ptr: None,
            ripples: Vec::new(),
        }
    }

    fn fit(&mut self, rect: Rect) {
        let cols = (rect.width() / CELL.x).ceil() as usize;
        let rows = (rect.height() / CELL.y).ceil() as usize;
        if cols == self.cols && rows == self.rows {
            self.origin = rect.min;
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.origin = rect.min;
        self.heat = vec![0.0; cols * rows];
        self.tint = vec![theme::FAINT; cols * rows];
        self.base = (0..cols * rows)
            .map(|i| {
                let (c, r) = ((i % cols) as f32, (i / cols) as f32);
                let n = smooth_noise(c * 0.11, r * 0.17) * 0.65 + hash(c as i32, r as i32) * 0.35;
                ((n - 0.58) * 0.55).max(0.0)
            })
            .collect();
    }

    pub fn ripple(&mut self, at: Pos2, now: f64, color: Color32) {
        if self.ripples.len() > 6 {
            self.ripples.remove(0);
        }
        self.ripples.push(Ripple { at, born: now, color });
    }

    fn deposit(&mut self, p: Pos2, amount: f32, color: Color32) {
        let sigma = 17.0f32;
        let reach = (sigma * 2.6 / CELL.x) as i32 + 1;
        let cx = ((p.x - self.origin.x) / CELL.x) as i32;
        let cy = ((p.y - self.origin.y) / CELL.y) as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (c, r) = (cx + dx, cy + dy);
                if c < 0 || r < 0 || c as usize >= self.cols || r as usize >= self.rows {
                    continue;
                }
                let center = self.origin + vec2((c as f32 + 0.5) * CELL.x, (r as f32 + 0.5) * CELL.y);
                let d2 = (center - p).length_sq();
                let w = (-d2 / (2.0 * sigma * sigma)).exp() * amount;
                if w < 0.01 {
                    continue;
                }
                let i = r as usize * self.cols + c as usize;
                self.heat[i] = (self.heat[i] + w).min(1.25);
                self.tint[i] = mix(self.tint[i], color, (w * 2.0).min(1.0));
            }
        }
    }

    /// Paints the field and returns true while it is still moving.
    pub fn paint(&mut self, painter: &Painter, rect: Rect, ptr: Option<Pos2>, now: f64, dt: f32, accent: Color32) -> bool {
        self.fit(rect);
        let decay = (-dt / 0.38).exp();
        for h in &mut self.heat {
            *h *= decay;
        }

        // the wake: heat deposited along the pointer's path
        let ptr = ptr.filter(|p| rect.contains(*p));
        if let (Some(p), Some(last)) = (ptr, self.last_ptr) {
            let delta = p - last;
            let dist = delta.length();
            if dist > 0.5 {
                let steps = (dist / 6.0).ceil().min(60.0) as usize;
                let amount = (0.10 + dist.min(80.0) / 400.0).min(0.32);
                for s in 1..=steps {
                    let q = last + delta * (s as f32 / steps as f32);
                    self.deposit(q, amount, accent);
                }
            }
        }
        self.last_ptr = ptr;

        // click ripples: a ring of heat that runs outward
        let mut live = Vec::new();
        for rp in self.ripples.drain(..) {
            let age = (now - rp.born) as f32;
            if age < 1.1 {
                live.push(rp);
            }
        }
        self.ripples = live;
        let ripples: Vec<(Pos2, f32, Color32)> =
            self.ripples.iter().map(|r| (r.at, (now - r.born) as f32, r.color)).collect();

        let font = theme::mono(12.0);
        let galleys: Vec<_> =
            FIELD_RAMP.iter().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), Color32::PLACEHOLDER)).collect();
        let half = vec2(CELL.x * 0.5, CELL.y * 0.5);
        let mut max_heat = 0.0f32;
        let clip = painter.clip_rect();

        for r in 0..self.rows {
            for c in 0..self.cols {
                let i = r * self.cols + c;
                let center = self.origin + vec2((c as f32 + 0.5) * CELL.x, (r as f32 + 0.5) * CELL.y);
                if !clip.contains(center) {
                    continue;
                }
                let mut h = self.heat[i];
                let mut tint = self.tint[i];
                for (at, age, color) in &ripples {
                    let radius = age * 420.0;
                    let d = (center - *at).length();
                    let band = 1.0 - ((d - radius).abs() / 22.0);
                    if band > 0.0 {
                        let fade = (1.0 - age / 1.1).max(0.0);
                        let w = band * fade * 0.9;
                        h += w;
                        tint = mix(tint, *color, w);
                    }
                }
                max_heat = max_heat.max(h);
                let v = self.base[i] + h;
                let idx = ((v * (FIELD_RAMP.len() - 1) as f32).round() as usize).min(FIELD_RAMP.len() - 1);
                if idx == 0 {
                    continue;
                }
                let hot = h.min(1.0);
                let color = if hot < 0.02 {
                    Color32::from_rgba_unmultiplied(0x48, 0x4E, 0x58, 70)
                } else {
                    let c = mix(theme::FAINT, tint, (hot * 1.6).min(1.0));
                    let c = mix(c, Color32::WHITE, ((hot - 0.7) * 1.2).max(0.0));
                    c.gamma_multiply(0.30 + 0.70 * hot)
                };
                let g = &galleys[idx];
                let pos = center - half + vec2((CELL.x - g.size().x) * 0.5, (CELL.y - g.size().y) * 0.5);
                painter.galley(pos, g.clone(), color);
            }
        }
        max_heat > 0.015 || !self.ripples.is_empty()
    }
}

// ── ascii-wake: the orb in the sidebar ─────────────────────────────────────

const ORB_RAMP: &[char] = &['.', ',', '-', '~', ':', ';', '=', '!', '*', '#', '$', '@'];

pub struct AsciiOrb {
    angle: f32,
    rings: Vec<(f64, Color32)>,
    light: egui::Vec2,
}

impl AsciiOrb {
    pub fn new() -> Self {
        Self { angle: 0.6, rings: Vec::new(), light: vec2(-0.45, -0.55) }
    }

    pub fn pulse(&mut self, now: f64, color: Color32) {
        if self.rings.last().is_some_and(|(t, _)| now - *t < 0.07) {
            return; // at 100 cps one ring every 70 ms is plenty
        }
        if self.rings.len() > 8 {
            self.rings.remove(0);
        }
        self.rings.push((now, color));
    }

    /// `activity` 0..1 speeds the spin; `tint` colours the lit side.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        painter: &Painter,
        rect: Rect,
        ptr: Option<Pos2>,
        now: f64,
        dt: f32,
        activity: f32,
        tint: Color32,
        still: bool,
    ) -> bool {
        let speed = if still { 0.0 } else { 0.18 + activity * 2.4 };
        self.angle = (self.angle + speed * dt) % std::f32::consts::TAU;
        self.rings.retain(|(t, _)| now - *t < 1.0);

        let cell = vec2(7.0, 12.0);
        let center = rect.center();
        let radius = (rect.height() * 0.46).min(rect.width() * 0.32);

        // the light leans toward the pointer: the wake of the orb
        let target = match ptr.filter(|p| rect.expand(40.0).contains(*p)) {
            Some(p) => ((p - center) / radius).clamp(vec2(-1.2, -1.2), vec2(1.2, 1.2)),
            None => vec2(-0.45, -0.55),
        };
        let k = 1.0 - (-dt * 5.0).exp();
        self.light += (target - self.light) * k;
        let l = {
            let v = [self.light.x * 0.8, self.light.y * 0.8, 0.75f32];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            [v[0] / n, v[1] / n, v[2] / n]
        };

        let font = theme::mono(11.0);
        let galleys: Vec<_> =
            ORB_RAMP.iter().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), Color32::PLACEHOLDER)).collect();
        let cols = (rect.width() / cell.x) as i32;
        let rows = (rect.height() / cell.y) as i32;
        let x0 = center.x - cols as f32 * cell.x * 0.5;
        let y0 = center.y - rows as f32 * cell.y * 0.5;
        let (sa, ca) = self.angle.sin_cos();
        let tilt = 0.35f32;
        let (st, ct) = tilt.sin_cos();

        for r in 0..rows {
            for c in 0..cols {
                let px = x0 + (c as f32 + 0.5) * cell.x;
                let py = y0 + (r as f32 + 0.5) * cell.y;
                let nx = (px - center.x) / radius;
                let ny = (py - center.y) / radius;
                let d2 = nx * nx + ny * ny;
                let d = d2.sqrt();

                // rings travel from the core outward, past the surface
                let mut ring = 0.0f32;
                let mut ring_color = tint;
                for (t, color) in &self.rings {
                    let age = (now - *t) as f32;
                    let rr = age * 1.9;
                    let band = 1.0 - ((d - rr).abs() / 0.13);
                    if band > 0.0 {
                        let w = band * (1.0 - age).max(0.0);
                        if w > ring {
                            ring = w;
                            ring_color = *color;
                        }
                    }
                }

                if d2 > 1.0 {
                    if ring > 0.05 && d < 1.7 {
                        let g = &galleys[(ring * 3.0) as usize % 4];
                        painter.galley(pos2(px - 3.0, py - 6.5), g.clone(), ring_color.gamma_multiply(ring * 0.8));
                    }
                    continue;
                }
                let nz = (1.0 - d2).sqrt();
                // rotate the surface point (for the pattern) around Y, then tilt around X
                let rx = nx * ca + nz * sa;
                let rz = -nx * sa + nz * ca;
                let ry = ny * ct - rz * st;
                let rz2 = ny * st + rz * ct;
                let lon = rz2.atan2(rx);
                let lat = ry.asin();
                let bands = 0.5 + 0.5 * (lon * 5.0).sin() * (lat * 4.0).cos();

                let lambert = (nx * l[0] + ny * l[1] + nz * l[2]).max(0.0);
                let lum = (0.08 + 0.92 * lambert * (0.62 + 0.38 * bands) + ring * 0.6).clamp(0.0, 1.0);
                let idx = ((lum * (ORB_RAMP.len() - 1) as f32) as usize).min(ORB_RAMP.len() - 1);
                let base = mix(theme::GHOST, theme::DIM, lum);
                let color = mix(base, tint, (lum * (0.35 + activity * 0.65)).min(1.0));
                let color = mix(color, ring_color, ring);
                painter.galley(pos2(px - 3.2, py - 6.5), galleys[idx].clone(), color);
            }
        }
        speed > 0.0 || !self.rings.is_empty() || (self.light - target).length() > 0.01
    }
}

// ── heat-word: dot-matrix text ─────────────────────────────────────────────

fn glyph5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        _ => [0; 7],
    }
}

/// Dot positions (in pitch units) for a word.
fn word_dots(text: &str) -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let g = glyph5x7(ch);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    v.push(((i * 6 + col) as f32, row as f32));
                }
            }
        }
    }
    v
}

pub fn word_size(text: &str, pitch: f32) -> egui::Vec2 {
    let n = text.chars().count().max(1);
    vec2(((n * 6 - 1) as f32) * pitch, 7.0 * pitch)
}

#[derive(Clone, Default)]
struct WordState {
    heat: Vec<f32>,
}

/// Paints a dot-matrix word that heats under the pointer, glows with `activity`
/// (0..1, the live click rate) and flashes a sweep at `last_click`.
#[allow(clippy::too_many_arguments)]
pub fn heat_word(
    ctx: &egui::Context,
    painter: &Painter,
    sprites: &Sprites,
    id: Id,
    text: &str,
    origin: Pos2,
    pitch: f32,
    ptr: Option<Pos2>,
    activity: f32,
    since_click: f32,
    now: f64,
    dt: f32,
) -> bool {
    let dots = word_dots(text);
    let mut st: WordState = ctx.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    if st.heat.len() != dots.len() {
        st.heat = vec![0.0; dots.len()];
    }
    let width = word_size(text, pitch).x;
    let sweep_x = since_click * 1.6 * width.max(60.0) - 20.0;
    let mut moving = false;
    let mut dq = Quads::new(&sprites.dot);
    let mut gq = Quads::new(&sprites.glow);
    for (i, (cx, cy)) in dots.iter().enumerate() {
        let p = origin + vec2(cx * pitch + pitch * 0.5, cy * pitch + pitch * 0.5);
        let mut target = 0.0f32;
        if let Some(q) = ptr {
            let d2 = (q - p).length_sq();
            target = target.max((-d2 / (2.0 * 16.0 * 16.0)).exp() * 0.75);
        }
        if activity > 0.0 {
            let wave = 0.5 + 0.5 * ((now as f32) * 6.0 - cx * 0.55).sin();
            target = target.max(activity * (0.35 + 0.30 * wave));
        }
        if since_click < 0.9 {
            let dx = p.x - origin.x - sweep_x;
            let w = (-dx * dx / (2.0 * 9.0 * 9.0)).exp() * (1.0 - since_click / 0.9);
            target = target.max(w * 0.95);
        }
        let h = &mut st.heat[i];
        let rate = if target > *h { 16.0 } else { 3.2 };
        *h += (target - *h) * (1.0 - (-dt * rate).exp());
        if (target - *h).abs() > 0.01 {
            moving = true;
        }
        let hv = *h;
        // Resting dots sit at a readable grey, then ramp into the heat colours.
        let color = if hv < 0.28 { mix(theme::FAINT, heat(0.28), hv / 0.28) } else { heat(hv) };
        dq.add(p, pitch * (0.30 + 0.10 * hv), color);
        if hv > 0.12 {
            gq.add(p, pitch * (1.2 + 1.2 * hv), additive(color, 0.35 * hv));
        }
    }
    gq.paint(painter);
    dq.paint(painter);
    ctx.data_mut(|d| d.insert_temp(id, st));
    moving
}

// ── heat-word: hover glow on every card ────────────────────────────────────

/// A soft spotlight plus a heated dot lattice under the pointer, clipped to `rect`.
pub fn card_glow(painter: &Painter, sprites: &Sprites, rect: Rect, ptr: Pos2, strength: f32, accent: Color32) {
    if strength <= 0.01 {
        return;
    }
    let p = painter.with_clip_rect(rect.shrink(1.0).intersect(painter.clip_rect()));
    let mut gq = Quads::new(&sprites.glow);
    gq.add(ptr, 130.0, additive(accent, 0.035 * strength));
    gq.paint(&p);

    let spacing = 14.0;
    let reach = 80.0;
    let mut dq = Quads::new(&sprites.dot);
    let x_start = rect.left() + ((ptr.x - reach - rect.left()) / spacing).floor().max(0.0) * spacing + spacing * 0.5;
    let y_start = rect.top() + ((ptr.y - reach - rect.top()) / spacing).floor().max(0.0) * spacing + spacing * 0.5;
    let mut y = y_start;
    while y < (ptr.y + reach).min(rect.bottom()) {
        let mut x = x_start;
        while x < (ptr.x + reach).min(rect.right()) {
            let d2 = (pos2(x, y) - ptr).length_sq();
            let h = (-d2 / (2.0 * 38.0 * 38.0)).exp() * strength;
            if h > 0.04 {
                dq.add(pos2(x, y), 0.9 + 0.4 * h, heat(h * 0.6).gamma_multiply(0.08 + 0.22 * h));
            }
            x += spacing;
        }
        y += spacing;
    }
    dq.paint(&p);
}

/// A soft coloured halo behind something (status dots, active rows).
pub fn halo(painter: &Painter, sprites: &Sprites, center: Pos2, radius: f32, color: Color32, strength: f32) {
    let mut gq = Quads::new(&sprites.glow);
    gq.add(center, radius, additive(color, strength));
    gq.paint(painter);
}

// ── springs (liq-toggle) ───────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

impl Spring {
    pub fn at(x: f32) -> Self {
        Self { x, v: 0.0 }
    }
    /// Semi-implicit Euler in small steps, so stiff springs stay stable at 30 fps.
    pub fn step(&mut self, target: f32, k: f32, damping: f32, dt: f32) {
        let n = ((dt / 0.004).ceil() as usize).clamp(1, 16);
        let h = dt / n as f32;
        for _ in 0..n {
            let a = -k * (self.x - target) - damping * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
    }
    pub fn settled(&self, target: f32) -> bool {
        (self.x - target).abs() < 0.002 && self.v.abs() < 0.01
    }
}

/// Text with letter spacing, used for small all-caps labels.
pub fn spaced(painter: &Painter, pos: Pos2, anchor: Align2, text: &str, font: egui::FontId, color: Color32, gap: f32) -> Rect {
    let galleys: Vec<_> = text.chars().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), color)).collect();
    let width: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() + gap * (galleys.len().saturating_sub(1)) as f32;
    let height = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max);
    let rect = anchor.anchor_size(pos, vec2(width, height));
    let mut x = rect.left();
    for g in galleys {
        let w = g.size().x;
        painter.galley(pos2(x, rect.top()), g, color);
        x += w + gap;
    }
    rect
}
