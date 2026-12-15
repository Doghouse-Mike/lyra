//! Procedural record-sleeve PNG covers for [`crate::mock::MockCatalog::image`].
//!
//! Draws anti-aliased geometric compositions and crisp geometric-sans album titles into an RGB
//! buffer and wraps it in a spec-compliant stored-DEFLATE PNG with zero external dependencies.

pub type SleevePalette = ([u8; 3], [u8; 3], [u8; 3], [u8; 3]);

/// Curated studio palettes for mock albums and playlists: `(bg, accent, ink, secondary)`.
pub const SLEEVE_PALETTES: &[SleevePalette] = &[
    // 0: Midnight Arcade — Neon Tides (deep indigo, coral red, warm ivory, slate blue)
    (
        [0x18, 0x24, 0x38],
        [0xD9, 0x53, 0x4F],
        [0xF2, 0xEF, 0xE9],
        [0x2D, 0x4A, 0x6E],
    ),
    // 1: Glass Gardens — Aurelie Vance (alabaster sage, botanical green, warm gold, mist)
    (
        [0xE6, 0xEA, 0xE4],
        [0x21, 0x42, 0x35],
        [0x1C, 0x2B, 0x24],
        [0xC4, 0xA5, 0x64],
    ),
    // 2: Low Orbit — The Satellites (warm charcoal, burnt terracotta, sand, steel)
    (
        [0x1D, 0x1F, 0x22],
        [0xC8, 0x5A, 0x32],
        [0xE8, 0xDD, 0xCE],
        [0x4B, 0x54, 0x5E],
    ),
    // 3: Velvet Static — Kairo (deep burgundy, dusty rose, cream, espresso)
    (
        [0x2E, 0x16, 0x20],
        [0xC9, 0x7B, 0x84],
        [0xF4, 0xEA, 0xE1],
        [0x6E, 0x2E, 0x41],
    ),
    // 4: Paper Moons — Lune & The Fold (warm ivory, ink charcoal, ochre, taupe)
    (
        [0xED, 0xE6, 0xD8],
        [0xD1, 0x8F, 0x3B],
        [0x22, 0x25, 0x2A],
        [0xB5, 0xAA, 0x96],
    ),
    // 5: Afterglow Theory — Sable (twilight slate, warm amber, rust, pale sky)
    (
        [0x1B, 0x26, 0x32],
        [0xDC, 0x8B, 0x3C],
        [0xF0, 0xE8, 0xDC],
        [0x8F, 0x3F, 0x2B],
    ),
    // 6: Chromatic — Iris Hale (gallery paper, cobalt, vermilion, ochre)
    (
        [0xF3, 0xF1, 0xEC],
        [0x28, 0x55, 0xA8],
        [0x1A, 0x1A, 0x1C],
        [0xD6, 0x42, 0x34],
    ),
    // 7: Northern Wires — Fjord Signal (fjord slate, ice blue, frost white, deep pine)
    (
        [0x24, 0x34, 0x40],
        [0x9B, 0xB4, 0xC2],
        [0xEB, 0xF1, 0xF5],
        [0x46, 0x63, 0x75],
    ),
    // 8: Heat Mirage — Dune Society (warm ochre, deep sienna, cream, terracotta)
    (
        [0xD9, 0x9B, 0x52],
        [0x6E, 0x2C, 0x1B],
        [0x24, 0x16, 0x10],
        [0xB5, 0x5C, 0x32],
    ),
    // 9: Soft Machines — Oto (matte graphite, Braun mint-teal, off-white, charcoal)
    (
        [0x2B, 0x2C, 0x30],
        [0x4F, 0xA3, 0x97],
        [0xEC, 0xEA, 0xE4],
        [0x4A, 0x4C, 0x52],
    ),
    // 10+: Editorial playlist sleeves
    (
        [0xB8, 0x28, 0x3A],
        [0xF2, 0xA3, 0xAD],
        [0xFA, 0xF5, 0xF5],
        [0x82, 0x1A, 0x28],
    ),
    (
        [0x1E, 0x4E, 0x78],
        [0x89, 0xC4, 0xE8],
        [0xF2, 0xF6, 0xFA],
        [0x14, 0x34, 0x52],
    ),
    (
        [0x1F, 0x56, 0x42],
        [0x8E, 0xC7, 0xAD],
        [0xF2, 0xF7, 0xF4],
        [0x15, 0x3B, 0x2D],
    ),
    (
        [0x36, 0x38, 0x42],
        [0xD4, 0x9A, 0x6A],
        [0xF4, 0xF2, 0xEE],
        [0x24, 0x26, 0x2E],
    ),
    (
        [0xB8, 0x54, 0x28],
        [0xF0, 0xC4, 0x8C],
        [0xFA, 0xF4, 0xEC],
        [0x85, 0x3A, 0x1A],
    ),
];

pub fn palette_hex(idx: usize) -> (String, String, String) {
    let (bg, accent, ink, _) = SLEEVE_PALETTES[idx % SLEEVE_PALETTES.len()];
    (hex(bg), hex(accent), hex(ink))
}

fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Renders a square record sleeve PNG (`side × side`, clamped to `64..=360`) for artwork slot `idx`.
pub fn render_cover_png(idx: usize, title: &str, artist: &str, requested_side: u32) -> Vec<u8> {
    let side = requested_side.clamp(64, 360) as usize;
    let mut canvas = Canvas::new(side);
    let (bg, accent, ink, sec) = SLEEVE_PALETTES[idx % SLEEVE_PALETTES.len()];
    canvas.fill(bg);

    match idx % 10 {
        0 => {
            // Concentric modernist arcs (Blue Note / electronic)
            canvas.fill_circle(0.72, 0.56, 0.44, sec, 1.0);
            canvas.fill_circle(0.72, 0.56, 0.28, accent, 1.0);
            canvas.fill_circle(0.72, 0.56, 0.11, bg, 1.0);
            canvas.stroke_circle(0.72, 0.56, 0.36, 0.005, ink, 0.35);
            canvas.fill_rect(0.08, 0.78, 0.34, 0.012, accent, 0.9);
        }
        1 => {
            // Overlapping botanical/architectural translucent discs
            canvas.fill_circle(0.36, 0.56, 0.29, accent, 0.92);
            canvas.fill_circle(0.64, 0.48, 0.25, sec, 0.78);
            canvas.stroke_circle(0.50, 0.52, 0.34, 0.004, ink, 0.28);
            canvas.fill_rect(0.08, 0.24, 0.84, 0.003, ink, 0.2);
        }
        2 => {
            // Planetary eclipse + orbital rings
            canvas.stroke_circle(0.50, 0.56, 0.38, 0.003, ink, 0.22);
            canvas.stroke_circle(0.50, 0.56, 0.29, 0.003, ink, 0.30);
            canvas.fill_circle(0.50, 0.56, 0.20, accent, 1.0);
            canvas.fill_circle(0.58, 0.52, 0.18, bg, 0.96);
            canvas.fill_circle(0.24, 0.42, 0.025, ink, 0.85);
        }
        3 => {
            // Bauhaus diagonal split + vertical rhythm bars
            canvas.fill_diagonal(0.45, true, sec, 0.85);
            for k in 0..7 {
                let x = 0.10 + k as f32 * 0.055;
                let h = 0.16 + ((k * 3) % 5) as f32 * 0.055;
                canvas.fill_rect(x, 0.90 - h, 0.028, h, accent, 0.92);
            }
            canvas.fill_circle(0.76, 0.32, 0.12, ink, 0.16);
        }
        4 => {
            // ECM Records style horizon + crescent moon
            canvas.fill_rect(0.0, 0.66, 1.0, 0.34, ink, 0.92);
            canvas.fill_rect(0.0, 0.62, 1.0, 0.04, sec, 0.75);
            canvas.fill_circle(0.68, 0.42, 0.16, accent, 1.0);
            canvas.fill_circle(0.74, 0.39, 0.145, bg, 1.0);
        }
        5 => {
            // Stacked twilight bands + framing hairline
            let bands = [
                (0.46, 0.10, sec, 0.85),
                (0.56, 0.10, accent, 0.92),
                (0.66, 0.08, ink, 0.18),
                (0.74, 0.26, [0x11, 0x18, 0x22], 0.9),
            ];
            for (y, h, c, a) in bands {
                canvas.fill_rect(0.08, y, 0.84, h, c, a);
            }
            canvas.fill_circle(0.50, 0.46, 0.13, accent, 1.0);
        }
        6 => {
            // Swiss grid quadrants (Josef Müller-Brockmann)
            canvas.fill_rect(0.08, 0.30, 0.40, 0.30, accent, 1.0);
            canvas.fill_rect(0.52, 0.30, 0.40, 0.30, sec, 1.0);
            canvas.fill_rect(0.08, 0.64, 0.84, 0.26, ink, 0.92);
            canvas.fill_circle(0.28, 0.45, 0.09, bg, 1.0);
            canvas.fill_circle(0.72, 0.45, 0.09, [0xE3, 0xA9, 0x2E], 1.0);
        }
        7 => {
            // Nordic diagonal acoustic lines
            for k in 0..9 {
                let y = 0.34 + k as f32 * 0.062;
                let thickness = 0.004 + (k % 3) as f32 * 0.0025;
                canvas.stroke_segment(0.08, y + 0.06, 0.92, y - 0.06, thickness, accent, 0.72);
            }
            canvas.fill_circle(0.76, 0.72, 0.14, sec, 0.95);
            canvas.stroke_circle(0.76, 0.72, 0.18, 0.004, ink, 0.45);
        }
        8 => {
            // Layered desert dunes + sun disc
            canvas.fill_circle(0.74, 0.34, 0.12, [0xF5, 0xEA, 0xD8], 0.95);
            canvas.fill_wave(0.54, 0.045, 5.2, 0.4, sec, 0.92);
            canvas.fill_wave(0.68, 0.040, 4.4, 2.1, accent, 0.96);
            canvas.fill_wave(0.82, 0.030, 6.0, 4.0, ink, 0.92);
        }
        _ => {
            // Braun / Dieter Rams perforated speaker matrix
            for r in 0..6 {
                for c in 0..6 {
                    let cx = 0.22 + c as f32 * 0.112;
                    let cy = 0.34 + r as f32 * 0.098;
                    let is_accent = r == 2 && c == 4;
                    canvas.fill_circle(
                        cx,
                        cy,
                        if is_accent { 0.032 } else { 0.024 },
                        if is_accent { accent } else { sec },
                        if is_accent { 1.0 } else { 0.9 },
                    );
                }
            }
            canvas.fill_rect(0.08, 0.24, 0.84, 0.004, ink, 0.25);
        }
    }

    // Typography band at top (high contrast against sleeve top area)
    let title_upper = title.to_uppercase();
    let artist_upper = artist.to_uppercase();
    let title_y = 0.085;
    let title_h = if title_upper.len() > 14 { 0.056 } else { 0.068 };
    canvas.draw_text(&title_upper, 0.08, title_y, title_h, 0.0085, ink, 0.96);
    canvas.draw_text(
        &artist_upper,
        0.08,
        title_y + title_h + 0.028,
        0.036,
        0.0055,
        ink,
        0.68,
    );

    // Subtle matte print paper grain
    canvas.add_grain(idx as u64);

    encode_png_rgb(&canvas.rgb, side as u32, side as u32)
}

struct Canvas {
    side: usize,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(side: usize) -> Self {
        Self {
            side,
            rgb: vec![0u8; side * side * 3],
        }
    }

    fn fill(&mut self, c: [u8; 3]) {
        for px in self.rgb.as_chunks_mut::<3>().0 {
            px.copy_from_slice(&c);
        }
    }

    #[inline]
    fn blend_px(&mut self, x: usize, y: usize, c: [u8; 3], a: f32) {
        if a <= 0.001 || x >= self.side || y >= self.side {
            return;
        }
        let i = (y * self.side + x) * 3;
        if a >= 0.999 {
            self.rgb[i..i + 3].copy_from_slice(&c);
            return;
        }
        let inv = 1.0 - a;
        self.rgb[i] = (self.rgb[i] as f32 * inv + c[0] as f32 * a).round() as u8;
        self.rgb[i + 1] = (self.rgb[i + 1] as f32 * inv + c[1] as f32 * a).round() as u8;
        self.rgb[i + 2] = (self.rgb[i + 2] as f32 * inv + c[2] as f32 * a).round() as u8;
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [u8; 3], alpha: f32) {
        let s = self.side as f32;
        let x0 = ((x * s).floor() as isize - 1).max(0) as usize;
        let y0 = ((y * s).floor() as isize - 1).max(0) as usize;
        let x1 = (((x + w) * s).ceil() as usize + 1).min(self.side);
        let y1 = (((y + h) * s).ceil() as usize + 1).min(self.side);
        let (rx0, ry0, rx1, ry1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            let dy = (ry0 - cy).max(cy - ry1);
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                let dx = (rx0 - cx).max(cx - rx1);
                let cov = (0.5 - dx.max(dy)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: [u8; 3], alpha: f32) {
        let s = self.side as f32;
        let (pxc, pyc, pr) = (cx * s, cy * s, r * s);
        let x0 = ((pxc - pr).floor() as isize - 1).max(0) as usize;
        let y0 = ((pyc - pr).floor() as isize - 1).max(0) as usize;
        let x1 = ((pxc + pr).ceil() as usize + 2).min(self.side);
        let y1 = ((pyc + pr).ceil() as usize + 2).min(self.side);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - pyc;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - pxc;
                let d = (dx * dx + dy * dy).sqrt() - pr;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: [u8; 3], alpha: f32) {
        let s = self.side as f32;
        let (pxc, pyc, pr, hw) = (cx * s, cy * s, r * s, (width * s * 0.5).max(0.6));
        let outer = pr + hw + 1.5;
        let x0 = ((pxc - outer).floor() as isize).max(0) as usize;
        let y0 = ((pyc - outer).floor() as isize).max(0) as usize;
        let x1 = ((pxc + outer).ceil() as usize + 1).min(self.side);
        let y1 = ((pyc + outer).ceil() as usize + 1).min(self.side);
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - pyc;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - pxc;
                let d = ((dx * dx + dy * dy).sqrt() - pr).abs() - hw;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    fn fill_diagonal(&mut self, offset: f32, below: bool, c: [u8; 3], alpha: f32) {
        let s = self.side as f32;
        for py in 0..self.side {
            let ny = (py as f32 + 0.5) / s;
            for px in 0..self.side {
                let nx = (px as f32 + 0.5) / s;
                let d = (ny - (nx * 0.72 + offset)) * s;
                let signed = if below { -d } else { d };
                let cov = (0.5 - signed).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    fn fill_wave(&mut self, y_base: f32, amp: f32, freq: f32, phase: f32, c: [u8; 3], alpha: f32) {
        let s = self.side as f32;
        let y0 = (((y_base - amp) * s).floor() as isize - 2).max(0) as usize;
        // Precompute wave height per column once instead of calling sin() inside the inner pixel loop.
        let wave_ys: Vec<f32> = (0..self.side)
            .map(|px| {
                let nx = (px as f32 + 0.5) / s;
                y_base + amp * (nx * freq + phase).sin()
            })
            .collect();
        for py in y0..self.side {
            let ny = (py as f32 + 0.5) / s;
            for (px, &wave_y) in wave_ys.iter().enumerate() {
                let d = (wave_y - ny) * s;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_segment(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        c: [u8; 3],
        alpha: f32,
    ) {
        let s = self.side as f32;
        let (ax, ay, bx, by) = (x0 * s, y0 * s, x1 * s, y1 * s);
        let hw = (width * s * 0.5).max(0.65);
        let pad = hw + 1.5;
        let min_x = (ax.min(bx) - pad).floor().max(0.0) as usize;
        let min_y = (ay.min(by) - pad).floor().max(0.0) as usize;
        let max_x = ((ax.max(bx) + pad).ceil() as usize + 1).min(self.side);
        let max_y = ((ay.max(by) + pad).ceil() as usize + 1).min(self.side);
        let (abx, aby) = (bx - ax, by - ay);
        let ab2 = (abx * abx + aby * aby).max(1e-6);
        for py in min_y..max_y {
            let p_y = py as f32 + 0.5;
            for px in min_x..max_x {
                let p_x = px as f32 + 0.5;
                let t = (((p_x - ax) * abx + (p_y - ay) * aby) / ab2).clamp(0.0, 1.0);
                let dx = p_x - (ax + abx * t);
                let dy = p_y - (ay + aby * t);
                let d = (dx * dx + dy * dy).sqrt() - hw;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        height: f32,
        stroke: f32,
        c: [u8; 3],
        alpha: f32,
    ) {
        let gw = height * 0.62;
        let advance = height * 0.76;
        let max_x = 0.92;
        let mut cursor = x;
        for ch in text.chars() {
            if cursor + gw > max_x {
                break;
            }
            if ch == ' ' {
                cursor += advance * 0.55;
                continue;
            }
            for &(x0, y0, x1, y1) in glyph_strokes(ch) {
                self.stroke_segment(
                    cursor + x0 * gw,
                    y + y0 * height,
                    cursor + x1 * gw,
                    y + y1 * height,
                    stroke,
                    c,
                    alpha,
                );
            }
            cursor += if ch == 'I' || ch == '1' || ch == '\'' || ch == '.' {
                advance * 0.55
            } else {
                advance
            };
        }
    }

    fn add_grain(&mut self, seed_in: u64) {
        let mut seed = seed_in.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA076_1D64_78BD_642F;
        for px in self.rgb.as_chunks_mut::<3>().0 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let delta = ((seed >> 56) as i16 % 7) - 3;
            for ch in px.iter_mut() {
                *ch = (*ch as i16 + delta).clamp(0, 255) as u8;
            }
        }
    }
}

/// Minimal geometric-sans stroke table in `[0, 1] × [0, 1]` glyph coordinates.
fn glyph_strokes(ch: char) -> &'static [(f32, f32, f32, f32)] {
    match ch {
        'A' => &[
            (0.0, 1.0, 0.5, 0.0),
            (0.5, 0.0, 1.0, 1.0),
            (0.18, 0.66, 0.82, 0.66),
        ],
        'B' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.90, 0.14),
            (0.90, 0.14, 0.90, 0.34),
            (0.90, 0.34, 0.72, 0.48),
            (0.0, 0.48, 0.78, 0.48),
            (0.78, 0.48, 0.96, 0.64),
            (0.96, 0.64, 0.96, 0.84),
            (0.96, 0.84, 0.78, 1.0),
            (0.78, 1.0, 0.0, 1.0),
        ],
        'C' => &[
            (0.92, 0.18, 0.72, 0.0),
            (0.72, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.06, 0.24),
            (0.06, 0.24, 0.06, 0.76),
            (0.06, 0.76, 0.30, 1.0),
            (0.30, 1.0, 0.72, 1.0),
            (0.72, 1.0, 0.92, 0.82),
        ],
        'D' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.62, 0.0),
            (0.62, 0.0, 0.94, 0.28),
            (0.94, 0.28, 0.94, 0.72),
            (0.94, 0.72, 0.62, 1.0),
            (0.62, 1.0, 0.0, 1.0),
        ],
        'E' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.88, 0.0),
            (0.0, 0.48, 0.72, 0.48),
            (0.0, 1.0, 0.90, 1.0),
        ],
        'F' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.88, 0.0),
            (0.0, 0.48, 0.70, 0.48),
        ],
        'G' => &[
            (0.92, 0.18, 0.72, 0.0),
            (0.72, 0.0, 0.30, 0.0),
            (0.30, 0.0, 0.06, 0.24),
            (0.06, 0.24, 0.06, 0.76),
            (0.06, 0.76, 0.30, 1.0),
            (0.30, 1.0, 0.76, 1.0),
            (0.76, 1.0, 0.94, 0.78),
            (0.94, 0.78, 0.94, 0.54),
            (0.94, 0.54, 0.56, 0.54),
        ],
        'H' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.94, 0.0, 0.94, 1.0),
            (0.0, 0.48, 0.94, 0.48),
        ],
        'I' => &[(0.28, 0.0, 0.28, 1.0)],
        'J' => &[
            (0.84, 0.0, 0.84, 0.76),
            (0.84, 0.76, 0.62, 1.0),
            (0.62, 1.0, 0.26, 1.0),
            (0.26, 1.0, 0.08, 0.80),
        ],
        'K' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.92, 0.0, 0.06, 0.54),
            (0.34, 0.38, 0.94, 1.0),
        ],
        'L' => &[(0.0, 0.0, 0.0, 1.0), (0.0, 1.0, 0.86, 1.0)],
        'M' => &[
            (0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 0.50, 0.60),
            (0.50, 0.60, 1.0, 0.0),
            (1.0, 0.0, 1.0, 1.0),
        ],
        'N' => &[
            (0.0, 1.0, 0.0, 0.0),
            (0.0, 0.0, 0.92, 1.0),
            (0.92, 1.0, 0.92, 0.0),
        ],
        'O' | '0' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.94, 0.24),
            (0.94, 0.24, 0.94, 0.76),
            (0.94, 0.76, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.06, 0.76),
            (0.06, 0.76, 0.06, 0.24),
            (0.06, 0.24, 0.30, 0.0),
        ],
        'P' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.94, 0.16),
            (0.94, 0.16, 0.94, 0.38),
            (0.94, 0.38, 0.72, 0.54),
            (0.72, 0.54, 0.0, 0.54),
        ],
        'Q' => &[
            (0.30, 0.0, 0.70, 0.0),
            (0.70, 0.0, 0.94, 0.24),
            (0.94, 0.24, 0.94, 0.76),
            (0.94, 0.76, 0.70, 1.0),
            (0.70, 1.0, 0.30, 1.0),
            (0.30, 1.0, 0.06, 0.76),
            (0.06, 0.76, 0.06, 0.24),
            (0.06, 0.24, 0.30, 0.0),
            (0.62, 0.74, 1.0, 1.04),
        ],
        'R' => &[
            (0.0, 0.0, 0.0, 1.0),
            (0.0, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.94, 0.16),
            (0.94, 0.16, 0.94, 0.38),
            (0.94, 0.38, 0.72, 0.54),
            (0.72, 0.54, 0.0, 0.54),
            (0.56, 0.54, 0.94, 1.0),
        ],
        'S' => &[
            (0.88, 0.16, 0.70, 0.0),
            (0.70, 0.0, 0.26, 0.0),
            (0.26, 0.0, 0.08, 0.18),
            (0.08, 0.18, 0.14, 0.38),
            (0.14, 0.38, 0.84, 0.60),
            (0.84, 0.60, 0.92, 0.82),
            (0.92, 0.82, 0.72, 1.0),
            (0.72, 1.0, 0.26, 1.0),
            (0.26, 1.0, 0.06, 0.82),
        ],
        'T' => &[(0.0, 0.0, 1.0, 0.0), (0.50, 0.0, 0.50, 1.0)],
        'U' => &[
            (0.06, 0.0, 0.06, 0.74),
            (0.06, 0.74, 0.30, 1.0),
            (0.30, 1.0, 0.70, 1.0),
            (0.70, 1.0, 0.94, 0.74),
            (0.94, 0.74, 0.94, 0.0),
        ],
        'V' => &[(0.0, 0.0, 0.50, 1.0), (0.50, 1.0, 1.0, 0.0)],
        'W' => &[
            (0.0, 0.0, 0.22, 1.0),
            (0.22, 1.0, 0.50, 0.40),
            (0.50, 0.40, 0.78, 1.0),
            (0.78, 1.0, 1.0, 0.0),
        ],
        'X' => &[(0.04, 0.0, 0.96, 1.0), (0.96, 0.0, 0.04, 1.0)],
        'Y' => &[
            (0.0, 0.0, 0.50, 0.50),
            (1.0, 0.0, 0.50, 0.50),
            (0.50, 0.50, 0.50, 1.0),
        ],
        'Z' => &[
            (0.04, 0.0, 0.96, 0.0),
            (0.96, 0.0, 0.04, 1.0),
            (0.04, 1.0, 0.96, 1.0),
        ],
        '&' => &[
            (0.92, 0.96, 0.16, 0.24),
            (0.16, 0.24, 0.24, 0.04),
            (0.24, 0.04, 0.56, 0.04),
            (0.56, 0.04, 0.64, 0.24),
            (0.64, 0.24, 0.10, 0.70),
            (0.10, 0.70, 0.18, 0.96),
            (0.18, 0.96, 0.58, 0.96),
            (0.58, 0.96, 0.92, 0.58),
        ],
        '-' => &[(0.15, 0.50, 0.85, 0.50)],
        '.' => &[(0.24, 0.92, 0.30, 0.98)],
        '\'' => &[(0.28, 0.0, 0.24, 0.24)],
        '1' => &[(0.12, 0.20, 0.42, 0.0), (0.42, 0.0, 0.42, 1.0)],
        '2' => &[
            (0.08, 0.20, 0.30, 0.0),
            (0.30, 0.0, 0.72, 0.0),
            (0.72, 0.0, 0.92, 0.22),
            (0.92, 0.22, 0.08, 1.0),
            (0.08, 1.0, 0.94, 1.0),
        ],
        _ => &[],
    }
}

/// Encodes an RGB8 buffer into a valid PNG using stored (uncompressed) zlib/DEFLATE blocks
/// written directly into the output buffer in a single allocation.
fn encode_png_rgb(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let row_len = width as usize * 3;
    let stride = row_len + 1; // 1 filter byte + RGB row
    let h = height as usize;
    let raw_len = h * stride;
    let rows_per_block = (65535 / stride).max(1);
    let block_count = h.div_ceil(rows_per_block);
    let zlib_len = 2 + raw_len + block_count * 5 + 4;

    let mut out = Vec::with_capacity(8 + 25 + 12 + zlib_len + 12);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type: Truecolor RGB
    write_chunk(&mut out, b"IHDR", &ihdr);

    // Stream IDAT directly into `out`.
    let idat_len_pos = out.len();
    out.extend_from_slice(&(zlib_len as u32).to_be_bytes());
    let idat_crc_start = out.len();
    out.extend_from_slice(b"IDAT");
    out.push(0x78); // CMF: deflate, 32K window
    out.push(0x01); // FLG: no preset dict, FCHECK valid

    let mut adler = Adler32::new();
    let mut y = 0;
    while y < h {
        let y_end = (y + rows_per_block).min(h);
        let block_len = ((y_end - y) * stride) as u16;
        let is_final = y_end == h;
        out.push(if is_final { 0x01 } else { 0x00 });
        out.extend_from_slice(&block_len.to_le_bytes());
        out.extend_from_slice(&(!block_len).to_le_bytes());
        for row_idx in y..y_end {
            out.push(0); // filter type 0 (None)
            let start = row_idx * row_len;
            let row = &rgb[start..start + row_len];
            out.extend_from_slice(row);
            adler.update_byte(0);
            adler.update(row);
        }
        y = y_end;
    }
    out.extend_from_slice(&adler.finish().to_be_bytes());

    let actual_zlib_len = (out.len() - idat_crc_start - 4) as u32;
    out[idat_len_pos..idat_len_pos + 4].copy_from_slice(&actual_zlib_len.to_be_bytes());
    let crc = !crc32_update(0xFFFF_FFFF, &out[idat_crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());

    write_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    crc = crc32_update(crc, kind);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc
}

struct Adler32 {
    s1: u32,
    s2: u32,
}

impl Adler32 {
    const MOD: u32 = 65521;
    /// Maximum bytes before `s2` can overflow `u32` without a modulo reduction.
    const NMAX: usize = 5552;

    fn new() -> Self {
        Self { s1: 1, s2: 0 }
    }

    #[inline]
    fn update_byte(&mut self, b: u8) {
        self.s1 += b as u32;
        if self.s1 >= Self::MOD {
            self.s1 -= Self::MOD;
        }
        self.s2 += self.s1;
        if self.s2 >= Self::MOD {
            self.s2 -= Self::MOD;
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(Self::NMAX) {
            for &b in chunk {
                self.s1 += b as u32;
                self.s2 += self.s1;
            }
            self.s1 %= Self::MOD;
            self.s2 %= Self::MOD;
        }
    }

    fn finish(self) -> u32 {
        (self.s2 << 16) | self.s1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_standard_vectors() {
        let crc = !crc32_update(0xFFFF_FFFF, b"123456789");
        assert_eq!(crc, 0xCBF4_3926);

        let mut adler = Adler32::new();
        adler.update(b"Wikipedia");
        assert_eq!(adler.finish(), 0x11E6_0398);
    }
}
