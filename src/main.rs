//! Calculadora-Zero: Ultra-fast circular calculator in pure Rust + custom Wayland engine.
//! Visually and functionally faithful to https://github.com/Maxdesigna7x/calculadora,
//! with zero GTK4, Cairo, Pango, or GLib dependencies.
mod calc;
use calc::{Calc, evaluate};
use calc_wayland::{
    Action, App, Input, Options, Ui,
    paint::{Canvas, Rect},
};
use std::time::{Duration, Instant};

const WIN_W: i32 = 348;
const WIN_H: i32 = 600;
const BG: u32 = 0x131313;
const FG: u32 = 0xf5f5f5;
const PREVIEW_FG: u32 = 0xaaaaaa;
const SMALL_FG: u32 = 0xcccccc;
const SMALL_HOVER: u32 = 0x353535;
const DIGIT_BG: u32 = 0x333334;
const OP_BG: u32 = 0x494949;
const BTN_HOVER: u32 = 0x595959;
const BTN_ACTIVE: u32 = 0x777777;
const ACCENT_BG: u32 = 0xe2e2e2;
const ACCENT_HOVER: u32 = 0xffffff;
const ACCENT_FG: u32 = 0x141414;
const POP_BG: u32 = 0x242424;
const POP_BORDER: u32 = 0x3a3a3e;
const POP_HOVER: u32 = 0x36363a;

const KEYS: [char; 20] = [
    'C', 'p', '%', '/',
    '7', '8', '9', '*',
    '4', '5', '6', '-',
    '1', '2', '3', '+',
    '0', '.', 'b', '=',
];

fn pretty(s: &str) -> String {
    s.replace('*', "×").replace('/', "÷").replace('-', "−")
}

fn button_rect(index: usize) -> Rect {
    let col = (index % 4) as i32;
    let row = (index / 4) as i32;
    let x = 14 + col * (74 + 8);
    let y = 182 + row * (74 + 8);
    Rect(x, y, 74, 74)
}

fn history_btn() -> Rect {
    Rect(10, 6, 32, 32)
}
fn min_btn() -> Rect {
    Rect(WIN_W - 10 - 32 - 4 - 32, 6, 32, 32)
}
fn close_btn() -> Rect {
    Rect(WIN_W - 10 - 32, 6, 32, 32)
}

struct CalcApp {
    calc: Calc,
    preview_text: String,
    display_text: String,
    history_open: bool,
    pressed_btn: Option<usize>,
}

impl CalcApp {
    fn new() -> Self {
        Self {
            calc: Calc::default(),
            preview_text: String::new(),
            display_text: "0".into(),
            history_open: false,
            pressed_btn: None,
        }
    }

    fn press(&mut self, key: char) {
        self.calc.press(key);
        let s = &self.calc.input;
        let result = evaluate(s);
        self.preview_text = if self.calc.done {
            format!("{} =", pretty(&self.calc.history[0].0))
        } else if s.is_empty() {
            String::new()
        } else {
            match result {
                Ok(v) if v != *s && s.contains(['+', '-', '*', '/', '%', ')']) => {
                    format!("= {}", pretty(&v))
                }
                Err(msg) if key == '=' => msg.into(),
                _ => String::new(),
            }
        };
        self.display_text = if s.is_empty() {
            "0".into()
        } else {
            pretty(s)
        };
    }

    fn popover_rect(&self) -> Rect {
        let rows = self.calc.history.len().max(1) as i32;
        let h = 24 + rows * 36 + (rows - 1) * 4;
        Rect(14, 44, 260, h.min(WIN_H - 60))
    }
}

fn shortcut(evdev: u32, text: &str) -> Option<char> {
    // Evdev keycodes for special/numpad keys
    match evdev {
        14 => return Some('b'),  // BackSpace
        111 => return Some('C'), // Delete
        28 | 96 => return Some('='), // Enter / KP_Enter
        83 => return Some('.'),  // KP_Decimal
        78 => return Some('+'),  // KP_Add
        74 => return Some('-'),  // KP_Subtract
        55 => return Some('*'),  // KP_Multiply
        98 => return Some('/'),  // KP_Divide
        82 => return Some('0'),  // KP_0
        79 => return Some('1'),  // KP_1
        80 => return Some('2'),  // KP_2
        81 => return Some('3'),  // KP_3
        75 => return Some('4'),  // KP_4
        76 => return Some('5'),  // KP_5
        77 => return Some('6'),  // KP_6
        71 => return Some('7'),  // KP_7
        72 => return Some('8'),  // KP_8
        73 => return Some('9'),  // KP_9
        _ => {}
    }
    let ch = text.chars().next()?;
    match ch {
        'c' | 'C' => Some('C'),
        ',' => Some('.'),
        'x' | 'X' => Some('*'),
        c if "0123456789.+-*/()%=".contains(c) => Some(c),
        _ => None,
    }
}

impl App for CalcApp {
    fn input(&mut self, u: &mut Ui, event: Input) {
        match event {
            Input::Motion => {
                u.dirty();
            }
            Input::Button(272, pressed) => {
                let (mx, my) = u.cursor;
                if !pressed {
                    if let Some(idx) = self.pressed_btn.take() {
                        if button_rect(idx).has_circle(mx, my) {
                            self.press(KEYS[idx]);
                        }
                        u.dirty();
                    }
                    return;
                }

                // History popover open?
                if self.history_open {
                    let pop = self.popover_rect();
                    if pop.has(mx, my) {
                        if !self.calc.history.is_empty() {
                            let rel_y = my - (pop.1 + 12);
                            if rel_y >= 0 {
                                let idx = (rel_y / 40) as usize;
                                if let Some((_, val)) = self.calc.history.get(idx).cloned() {
                                    self.history_open = false;
                                    self.press('C');
                                    for ch in val.chars() {
                                        self.press(ch);
                                    }
                                    u.dirty();
                                    return;
                                }
                            }
                        }
                        return;
                    }
                    self.history_open = false;
                    u.dirty();
                    if history_btn().has_circle(mx, my) {
                        return;
                    }
                }

                // Top bar buttons
                if history_btn().has_circle(mx, my) {
                    self.history_open = !self.history_open;
                    u.dirty();
                    return;
                }
                if min_btn().has_circle(mx, my) {
                    u.action = Action::Min;
                    return;
                }
                if close_btn().has_circle(mx, my) {
                    u.quit = true;
                    return;
                }
                if my < 46 {
                    u.action = Action::Move;
                    return;
                }

                // Keypad buttons
                for i in 0..20 {
                    if button_rect(i).has_circle(mx, my) {
                        self.pressed_btn = Some(i);
                        u.dirty();
                        return;
                    }
                }
            }
            Input::Key(key, text) => {
                if u.ctrl() && key == 46 {
                    // Ctrl+C copies current display
                    u.action = Action::Copy(self.display_text.clone());
                    return;
                }
                if u.ctrl() || u.alt() || u.super_key() {
                    return;
                }
                if key == 1 {
                    if self.history_open {
                        self.history_open = false;
                        u.dirty();
                    } else {
                        u.quit = true;
                    }
                    return;
                }
                if let Some(k) = shortcut(key, &text) {
                    self.history_open = false;
                    self.press(k);
                    u.dirty();
                }
            }
            _ => {}
        }
    }

    fn draw(&mut self, u: &Ui, c: &mut Canvas) {
        c.fill(BG);
        let (mx, my) = u.cursor;

        // Top bar buttons
        let hb = history_btn();
        if !self.history_open && hb.has_circle(mx, my) {
            c.circle(hb, SMALL_HOVER);
        }
        draw_clock_icon(c, hb, SMALL_FG);

        let mb = min_btn();
        if !self.history_open && mb.has_circle(mx, my) {
            c.circle(mb, SMALL_HOVER);
        }
        c.text_centered(mb, "−", 16.0, SMALL_FG);

        let cb = close_btn();
        if !self.history_open && cb.has_circle(mx, my) {
            c.circle(cb, SMALL_HOVER);
        }
        c.text_centered(cb, "×", 16.0, SMALL_FG);

        // Preview line
        let preview_px = if self.preview_text.chars().count() > 23 {
            14.0
        } else {
            19.0
        };
        c.text_right_ellipsize_start(
            Rect(22, 58, WIN_W - 44, 32),
            &self.preview_text,
            preview_px,
            PREVIEW_FG,
        );

        // Readout line
        let input_len = self.calc.input.len();
        let display_px = if input_len > 17 {
            14.0
        } else if input_len > 9 {
            26.0
        } else {
            48.0
        };
        c.text_right_ellipsize_start(
            Rect(22, 92, WIN_W - 44, 68),
            &self.display_text,
            display_px,
            FG,
        );

        // 4x5 Circular keypad
        for (i, &k) in KEYS.iter().enumerate() {
            let r = button_rect(i);
            let hovered = !self.history_open && r.has_circle(mx, my);
            let active = self.pressed_btn == Some(i);
            let is_accent = matches!(k, 'C' | '=');
            let is_op = matches!(k, 'p' | '%' | '/' | '*' | '-' | '+');

            let bg = if is_accent {
                if active || hovered { ACCENT_HOVER } else { ACCENT_BG }
            } else if active {
                BTN_ACTIVE
            } else if hovered {
                BTN_HOVER
            } else if is_op {
                OP_BG
            } else {
                DIGIT_BG
            };
            let fg = if is_accent { ACCENT_FG } else { 0xfafafa };

            c.circle(r, bg);
            match k {
                'b' => draw_backspace_icon(c, r, fg),
                'C' => c.text_centered(r, "AC", 26.0, fg),
                'p' => c.text_centered(r, "( )", 30.0, fg),
                '=' => c.text_centered(r, "=", 36.0, fg),
                _ => {
                    let px = if is_op { 33.0 } else { 30.0 };
                    let label = pretty(&k.to_string());
                    c.text_centered(r, &label, px, fg);
                }
            }
        }

        // History popover
        if self.history_open {
            let pop = self.popover_rect();
            c.rect_alpha(Rect(pop.0 + 2, pop.1 + 4, pop.2, pop.3), 0x000000, 100);
            c.rounded_border(pop, 12, POP_BG, POP_BORDER);
            if self.calc.history.is_empty() {
                c.text_centered(pop, "Sin operaciones", 15.0, 0xbbbbbb);
            } else {
                for (i, (expr, res)) in self.calc.history.iter().enumerate() {
                    let row = Rect(pop.0 + 10, pop.1 + 12 + i as i32 * 40, pop.2 - 20, 36);
                    if row.has(mx, my) {
                        c.rounded(row, 10, POP_HOVER);
                    }
                    let text = pretty(&format!("{expr} = {res}"));
                    c.text_right_ellipsize_start(
                        Rect(row.0 + 8, row.1, row.2 - 16, row.3),
                        &text,
                        16.0,
                        0xeeeeee,
                    );
                }
            }
        }
    }
}

fn draw_clock_icon(c: &mut Canvas, r: Rect, col: u32) {
    let cx = r.0 as f32 + r.2 as f32 * 0.5;
    let cy = r.1 as f32 + r.3 as f32 * 0.5;
    c.arc_f(cx, cy, 8.0, -2.85, 2.65, 1.8, col);
    c.polyline(
        &[(cx - 8.0, cy - 7.0), (cx - 8.0, cy - 2.0), (cx - 3.0, cy - 2.0)],
        1.8,
        col,
    );
    c.polyline(
        &[(cx, cy - 4.5), (cx, cy), (cx + 3.0, cy + 2.0)],
        1.8,
        col,
    );
}

fn draw_backspace_icon(c: &mut Canvas, r: Rect, col: u32) {
    let cx = r.0 as f32 + r.2 as f32 * 0.5;
    let cy = r.1 as f32 + r.3 as f32 * 0.5;
    c.polyline(
        &[
            (cx - 12.5, cy),
            (cx - 5.5, cy - 8.5),
            (cx + 11.5, cy - 8.5),
            (cx + 11.5, cy + 8.5),
            (cx - 5.5, cy + 8.5),
            (cx - 12.5, cy),
        ],
        2.0,
        col,
    );
    c.line_f(cx - 1.5, cy - 4.0, cx + 6.5, cy + 4.0, 2.0, col);
    c.line_f(cx + 6.5, cy - 4.0, cx - 1.5, cy + 4.0, 2.0, col);
}

fn main() {
    let start = Instant::now();
    let mut args = std::env::args().skip(1);
    let mut bench = false;
    let mut preview: Option<(u64, String)> = None;
    let mut init_keys: Option<String> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bench" => bench = true,
            "--preview" => {
                let ms = args.next().and_then(|s| s.parse().ok()).unwrap_or(50);
                if let Some(p) = args.next() {
                    preview = Some((ms, p));
                }
            }
            "--keys" => {
                init_keys = args.next();
            }
            _ => {}
        }
    }

    let mut app = CalcApp::new();
    if let Some(ks) = init_keys {
        for ch in ks.chars() {
            app.press(ch);
        }
    }

    let opt = Options {
        title: "Calculadora",
        id: "veloz",
        size: (WIN_W, WIN_H),
        corner_radius: 37,
        bench: bench.then_some(start),
        preview: preview.map(|(ms, p)| (start + Duration::from_millis(ms), p)),
    };
    if let Err(e) = calc_wayland::run(app, opt) {
        eprintln!("Calculadora: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keypad_shortcuts() {
        for (ev, ch) in [
            (82, '0'),
            (73, '9'),
            (78, '+'),
            (74, '-'),
            (55, '*'),
            (98, '/'),
            (96, '='),
            (83, '.'),
            (14, 'b'),
            (111, 'C'),
        ] {
            assert_eq!(shortcut(ev, ""), Some(ch));
        }
    }
}
