//! Ultra-light software rasterizer for Calculadora-Zero.
//! Single sans font, anti-aliased circles, arcs, polylines, and 37px rounded window corners.
use ab_glyph::{Font, FontRef, point};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    pub fn has_circle(self, x: i32, y: i32) -> bool {
        let cx = self.0 as f32 + self.2 as f32 * 0.5;
        let cy = self.1 as f32 + self.3 as f32 * 0.5;
        let r = self.2.min(self.3) as f32 * 0.5;
        let dx = x as f32 + 0.5 - cx;
        let dy = y as f32 + 0.5 - cy;
        dx * dx + dy * dy <= r * r
    }
    pub fn inset(self, n: i32) -> Self {
        Self(self.0 + n, self.1 + n, (self.2 - 2 * n).max(0), (self.3 - 2 * n).max(0))
    }
    pub fn right(self) -> i32 {
        self.0 + self.2
    }
    pub fn bottom(self) -> i32 {
        self.1 + self.3
    }
}

#[inline]
pub fn mix(dst: u32, rgb: u32, alpha: u32) -> u32 {
    if alpha == 0 {
        return dst;
    }
    if alpha >= 255 {
        return rgb | 0xff00_0000;
    }
    let inv = 256 - alpha;
    let rb = ((dst & 0x00ff_00ff) * inv + (rgb & 0x00ff_00ff) * alpha) >> 8;
    let g = ((dst & 0x0000_ff00) * inv + (rgb & 0x0000_ff00) * alpha) >> 8;
    let da = dst >> 24;
    let a = ((255 * alpha + da * inv).min(65280) >> 8) << 24;
    a | (rb & 0x00ff_00ff) | (g & 0x0000_ff00)
}

pub struct GlyphMask {
    pub ox: i32,
    pub oy: i32,
    pub advance: f32,
    pub pixels: Vec<(i16, i16, u8)>,
}

pub struct FontAtlas {
    face: FontRef<'static>,
    cache: HashMap<(char, u16), GlyphMask>,
}

impl FontAtlas {
    pub fn new() -> Self {
        let custom = std::env::var("ZERO_FONT").unwrap_or_default();
        let bytes = [
            custom.as_str(),
            "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/cantarell/Cantarell-VF.otf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .iter()
        .filter(|p| !p.is_empty())
        .find_map(|p| std::fs::read(p).ok())
        .expect("No se encontró una fuente TrueType compatible");
        let face = FontRef::try_from_slice(bytes.leak()).expect("Fuente no compatible");
        Self {
            face,
            cache: HashMap::with_capacity(128),
        }
    }

    pub fn glyph(&mut self, ch: char, px_phys: u16) -> &GlyphMask {
        let px_phys = px_phys.max(6);
        if self.cache.len() > 1024 {
            self.cache.clear();
        }
        self.cache.entry((ch, px_phys)).or_insert_with(|| {
            let id = self.face.glyph_id(ch);
            let factor = px_phys as f32 / self.face.units_per_em().unwrap_or(1000.0);
            let advance = self.face.h_advance_unscaled(id) * factor;
            let mut mask = GlyphMask {
                ox: 0,
                oy: 0,
                advance,
                pixels: Vec::new(),
            };
            let scale = self.face.height_unscaled() * factor;
            if let Some(out) = self
                .face
                .outline_glyph(id.with_scale_and_position(scale, point(0.0, 0.0)))
            {
                let b = out.px_bounds();
                mask.ox = b.min.x as i32;
                mask.oy = b.min.y as i32;
                out.draw(|x, y, a| {
                    if a > 0.004 {
                        mask.pixels
                            .push((x as i16, y as i16, (a * 255.0).round() as u8));
                    }
                });
            }
            mask
        })
    }

    pub fn measure(&mut self, s: &str, px: f32, scale: i32) -> f32 {
        let px_phys = (px * scale as f32).round().max(6.0) as u16;
        let mut total = 0.0f32;
        for ch in s.chars() {
            total += self.glyph(ch, px_phys).advance;
        }
        total / scale as f32
    }
}

pub struct Canvas<'a> {
    pub p: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub k: i32,
    pub font: &'a mut FontAtlas,
}

impl<'a> Canvas<'a> {
    #[inline]
    pub fn stride(&self) -> i32 {
        self.w * self.k
    }

    #[inline]
    pub fn dot_phys(&mut self, x: i32, y: i32, ink: u32, alpha: u32) {
        let stride = self.stride();
        if x >= 0 && x < stride && y >= 0 && y < self.h * self.k {
            let idx = (y * stride + x) as usize;
            self.p[idx] = mix(self.p[idx], ink, alpha);
        }
    }

    pub fn fill(&mut self, col: u32) {
        self.p.fill(col | 0xff00_0000);
    }

    pub fn rect_alpha(&mut self, r: Rect, ink: u32, alpha: u32) {
        let x1 = (r.0 * self.k).max(0);
        let x2 = (r.right() * self.k).min(self.stride());
        let y1 = (r.1 * self.k).max(0);
        let y2 = (r.bottom() * self.k).min(self.h * self.k);
        let stride = self.stride();
        for j in y1..y2 {
            let row = (j * stride) as usize;
            for i in x1..x2 {
                let idx = row + i as usize;
                self.p[idx] = mix(self.p[idx], ink, alpha);
            }
        }
    }

    pub fn circle(&mut self, r: Rect, col: u32) {
        let k = self.k as f32;
        let cx = (r.0 as f32 + r.2 as f32 * 0.5) * k;
        let cy = (r.1 as f32 + r.3 as f32 * 0.5) * k;
        let rad = (r.2.min(r.3) as f32 * 0.5) * k;
        let x1 = ((cx - rad - 1.0).floor() as i32).max(0);
        let x2 = ((cx + rad + 1.0).ceil() as i32).min(self.stride() - 1);
        let y1 = ((cy - rad - 1.0).floor() as i32).max(0);
        let y2 = ((cy + rad + 1.0).ceil() as i32).min(self.h * self.k - 1);
        let stride = self.stride();
        let solid = col | 0xff00_0000;
        for j in y1..=y2 {
            let dy = j as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            let row = (j * stride) as usize;
            for i in x1..=x2 {
                let dx = i as f32 + 0.5 - cx;
                let dist = (dx * dx + dy2).sqrt();
                let cov = rad - dist + 0.5;
                if cov >= 1.0 {
                    self.p[row + i as usize] = solid;
                } else if cov > 0.0 {
                    let idx = row + i as usize;
                    self.p[idx] = mix(self.p[idx], col, (cov * 255.0).round() as u32);
                }
            }
        }
    }

    pub fn rounded(&mut self, r: Rect, rad: i32, col: u32) {
        let x = r.0 * self.k;
        let y = r.1 * self.k;
        let w = r.2 * self.k;
        let h = r.3 * self.k;
        let radius = (rad * self.k).min(w / 2).min(h / 2).max(0);
        let stride = self.stride();
        let val = col | 0xff00_0000;
        for j in y.max(0)..(y + h).min(self.h * self.k) {
            let dy = radius - (j - y).min(y + h - 1 - j);
            let edge = if dy > 0 {
                let rf = radius as f32;
                let dyf = dy as f32 - 0.5;
                rf - (rf * rf - dyf * dyf).max(0.0).sqrt()
            } else {
                0.0
            };
            let pad = edge.ceil() as i32;
            let a = (x + pad).max(0);
            let b = (x + w - pad).min(stride);
            if a < b {
                let row = (j * stride) as usize;
                self.p[row + a as usize..row + b as usize].fill(val);
            }
            if pad > 0 {
                let cov = ((pad as f32 - edge) * 255.0).clamp(0.0, 255.0) as u32;
                self.dot_phys(x + pad - 1, j, col, cov);
                self.dot_phys(x + w - pad, j, col, cov);
            }
        }
    }

    pub fn rounded_border(&mut self, r: Rect, rad: i32, fill: u32, border: u32) {
        self.rounded(r, rad, border);
        self.rounded(r.inset(1), (rad - 1).max(0), fill);
    }

    pub fn mask_window_corners(&mut self, rad: i32, border_col: u32) {
        let w = self.w * self.k;
        let h = self.h * self.k;
        let k = self.k as f32;
        let radius = (rad * self.k).min(w / 2).min(h / 2);
        let stride = self.stride();
        let rf = radius as f32;
        let thick = k.max(1.0);
        let t_px = self.k.max(1);

        for j in 0..t_px {
            let top_row = (j * stride) as usize;
            let bot_row = ((h - 1 - j) * stride) as usize;
            for i in radius..(w - radius) {
                self.p[top_row + i as usize] = mix(self.p[top_row + i as usize], border_col, 255);
                self.p[bot_row + i as usize] = mix(self.p[bot_row + i as usize], border_col, 255);
            }
        }
        for j in radius..(h - radius) {
            let row = (j * stride) as usize;
            for i in 0..t_px {
                self.p[row + i as usize] = mix(self.p[row + i as usize], border_col, 255);
                self.p[row + (w - 1 - i) as usize] =
                    mix(self.p[row + (w - 1 - i) as usize], border_col, 255);
            }
        }

        let r_outer = rf;
        let r_inner = (rf - thick).max(0.0);
        for j in 0..radius {
            let dy = (rf - (j as f32 + 0.5)).max(0.0);
            for i in 0..radius {
                let dx = (rf - (i as f32 + 0.5)).max(0.0);
                let dist = (dx * dx + dy * dy).sqrt();
                let outer_cov = (r_outer - dist + 0.5).clamp(0.0, 1.0);
                let border_cov = if dist >= r_inner - 0.5 {
                    (dist - r_inner + 0.5).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                for &(px, py) in &[
                    (i, j),
                    (w - 1 - i, j),
                    (i, h - 1 - j),
                    (w - 1 - i, h - 1 - j),
                ] {
                    let idx = (py * stride + px) as usize;
                    if outer_cov <= 0.0 {
                        self.p[idx] = 0;
                    } else {
                        let mut c = self.p[idx];
                        if border_cov > 0.0 {
                            c = mix(c, border_col, (border_cov * 255.0).round() as u32);
                        }
                        if outer_cov < 1.0 {
                            let cov = (outer_cov * 255.0).round() as u32;
                            let r_c = (((c >> 16) & 0xff) * cov) >> 8;
                            let g_c = (((c >> 8) & 0xff) * cov) >> 8;
                            let b_c = ((c & 0xff) * cov) >> 8;
                            c = (cov << 24) | (r_c << 16) | (g_c << 8) | b_c;
                        }
                        self.p[idx] = c;
                    }
                }
            }
        }
    }

    pub fn line_f(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: u32) {
        let k = self.k as f32;
        let (x, y, u, v) = (x0 * k, y0 * k, x1 * k, y1 * k);
        let (dx, dy) = (u - x, v - y);
        let r = thick * k * 0.5 + 0.5;
        let pad = r.ceil() as i32;
        let norm = (dx * dx + dy * dy).max(1e-6);
        for j in (y.min(v).floor() as i32 - pad)..=(y.max(v).ceil() as i32 + pad) {
            for i in (x.min(u).floor() as i32 - pad)..=(x.max(u).ceil() as i32 + pad) {
                let a = i as f32 + 0.5 - x;
                let b = j as f32 + 0.5 - y;
                let t = ((a * dx + b * dy) / norm).clamp(0.0, 1.0);
                let dist = ((a - t * dx).powi(2) + (b - t * dy).powi(2)).sqrt();
                let q = r - dist;
                if q > 0.0 {
                    self.dot_phys(i, j, col, (q.min(1.0) * 255.0) as u32);
                }
            }
        }
    }

    pub fn polyline(&mut self, pts: &[(f32, f32)], thick: f32, col: u32) {
        for w in pts.windows(2) {
            self.line_f(w[0].0, w[0].1, w[1].0, w[1].1, thick, col);
        }
    }

    pub fn arc_f(
        &mut self,
        cx: f32,
        cy: f32,
        rad: f32,
        start_rad: f32,
        end_rad: f32,
        thick: f32,
        col: u32,
    ) {
        let steps = 32;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = start_rad + t * (end_rad - start_rad);
            pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
        }
        self.polyline(&pts, thick, col);
    }

    pub fn text_centered(&mut self, r: Rect, s: &str, px: f32, color: u32) {
        let w = self.font.measure(s, px, self.k);
        let x = r.0 as f32 + (r.2 as f32 - w) * 0.5;
        let baseline = r.1 as f32 + r.3 as f32 * 0.5 + px * 0.35;
        self.draw_text_at(x, baseline, s, px, color);
    }

    /// Right-aligned text with start-ellipsization ("…123456") matching Pango EllipsizeMode::Start.
    pub fn text_right_ellipsize_start(&mut self, r: Rect, s: &str, px: f32, color: u32) {
        if s.is_empty() {
            return;
        }
        let max_w = r.2 as f32;
        let full_w = self.font.measure(s, px, self.k);
        let draw_str: std::borrow::Cow<'_, str> = if full_w <= max_w {
            std::borrow::Cow::Borrowed(s)
        } else {
            let ell_w = self.font.measure("…", px, self.k);
            let avail = (max_w - ell_w).max(0.0);
            let chars: Vec<char> = s.chars().collect();
            let mut take = 0usize;
            let mut used = 0.0f32;
            let px_phys = (px * self.k as f32).round().max(6.0) as u16;
            for &ch in chars.iter().rev() {
                let cw = self.font.glyph(ch, px_phys).advance / self.k as f32;
                if used + cw > avail {
                    break;
                }
                used += cw;
                take += 1;
            }
            let mut out = String::from("…");
            for &ch in &chars[chars.len() - take..] {
                out.push(ch);
            }
            std::borrow::Cow::Owned(out)
        };
        let actual_w = self.font.measure(&draw_str, px, self.k);
        let x = r.0 as f32 + (max_w - actual_w).max(0.0);
        let baseline = r.1 as f32 + r.3 as f32 * 0.5 + px * 0.36;
        self.draw_text_at(x, baseline, &draw_str, px, color);
    }

    pub fn draw_text_at(&mut self, x: f32, baseline_y: f32, s: &str, px: f32, color: u32) {
        let k = self.k;
        let px_phys = (px * k as f32).round().max(6.0) as u16;
        let stride = self.stride();
        let max_y = self.h * k;
        let base_phys = (baseline_y * k as f32).round() as i32;
        let mut pen_f = x * k as f32;
        for ch in s.chars() {
            let pen = pen_f.round() as i32;
            let mask = self.font.glyph(ch, px_phys);
            let adv = mask.advance;
            for &(dx, dy, alpha) in &mask.pixels {
                let gx = pen + mask.ox + dx as i32;
                let gy = base_phys + mask.oy + dy as i32;
                if gx >= 0 && gx < stride && gy >= 0 && gy < max_y {
                    let idx = (gy * stride + gx) as usize;
                    self.p[idx] = mix(self.p[idx], color, alpha as u32);
                }
            }
            pen_f += adv;
        }
    }
}
