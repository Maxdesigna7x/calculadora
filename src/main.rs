mod calc;
use calc::{Calc, evaluate};
use gtk4::{self as gtk, Button, Label, Orientation::*, gdk, glib, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Instant};

fn pretty(s: &str) -> String {
    s.replace('*', "×").replace('/', "÷").replace('-', "−")
}

fn shortcut(k: gdk::Key) -> Option<char> {
    use gdk::Key as K;
    match k {
        K::BackSpace => Some('b'),
        K::Delete | K::c | K::C => Some('C'),
        K::Return | K::KP_Enter => Some('='),
        K::comma | K::KP_Decimal | K::KP_Separator => Some('.'),
        K::x | K::X => Some('*'),
        _ => k
            .to_unicode()
            .filter(|c| "0123456789.+-*/()%=".contains(*c)),
    }
}
fn icon(name: &str) -> Button {
    let b = Button::with_label(name);
    b.add_css_class("small");
    b
}
fn main() {
    let start = Instant::now();
    let bench = std::env::args().any(|x| x == "--bench");
    // SAFETY: before GTK initialization or any other threads. Respect user overrides.
    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    glib::set_prgname(Some("veloz"));
    glib::set_application_name("Calculadora");
    gtk::init().expect("Se necesita una sesión gráfica");
    let css = gtk::CssProvider::new();
    css.load_from_data(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let app = glib::MainLoop::new(None, false);
    let win = gtk::Window::builder()
        .title("Calculadora")
        .resizable(false)
        .build();
    let bar = gtk::Box::new(Horizontal, 4);
    bar.add_css_class("bar");
    let history = Button::new();
    let clock = gtk::DrawingArea::builder()
        .content_width(20)
        .content_height(20)
        .build();
    clock.set_draw_func(|_, ctx, width, height| {
        ctx.translate(width as f64 / 2., height as f64 / 2.);
        ctx.set_source_rgb(0.8, 0.8, 0.8);
        ctx.set_line_width(1.8);
        ctx.set_line_cap(gtk::cairo::LineCap::Round);
        ctx.arc(0., 0., 8., -2.85, 2.65);
        ctx.move_to(-8., -7.);
        ctx.line_to(-8., -2.);
        ctx.line_to(-3., -2.);
        ctx.move_to(0., -4.5);
        ctx.line_to(0., 0.);
        ctx.line_to(3., 2.);
        let _ = ctx.stroke();
    });
    history.set_child(Some(&clock));
    history.add_css_class("small");

    history.set_tooltip_text(Some("Historial de esta sesión"));
    let popup = gtk::Popover::new();
    popup.set_parent(&history);
    let menu = popup.clone();
    history.connect_clicked(move |_| menu.popup());
    let menu = popup.clone();
    history.connect_destroy(move |_| menu.unparent());
    bar.append(&history);
    let space = gtk::Box::new(Horizontal, 0);
    space.set_hexpand(true);
    bar.append(&space);
    for (name, tip) in [("−", "Minimizar"), ("×", "Cerrar (Esc)")] {
        let b = icon(name);
        b.set_tooltip_text(Some(tip));
        let w = win.downgrade();
        b.connect_clicked(move |_| {
            if let Some(w) = w.upgrade() {
                if name == "×" {
                    w.close()
                } else {
                    w.minimize()
                }
            }
        });
        bar.append(&b)
    }
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&bar));
    win.set_titlebar(Some(&handle));
    let body = gtk::Box::new(Vertical, 0);
    win.set_child(Some(&body));
    let label = |class: &str, height| {
        let l = Label::new(None);
        l.set_xalign(1.);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        l.set_height_request(height);
        l.add_css_class(class);
        body.append(&l);
        l
    };
    let preview = label("preview", 32);
    preview.set_margin_top(20);
    let display = label("readout", 68);
    display.set_margin_bottom(16);
    display.set_text("0");
    let state = Rc::new(RefCell::new(Calc::default()));
    let calc = state.clone();
    let press = Rc::new(move |key: char| {
        let mut c = calc.borrow_mut();
        c.press(key);
        let s = &c.input;
        let result = evaluate(s);
        let hint = if c.done {
            format!("{} =", pretty(&c.history[0].0))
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
        preview.set_text(&hint);
        preview.set_tooltip_text(Some(&hint));
        if hint.chars().count() > 23 {
            preview.add_css_class("long")
        } else {
            preview.remove_css_class("long")
        }
        if s.len() > 17 {
            display.add_css_class("long")
        } else {
            display.remove_css_class("long")
        }
        display.set_tooltip_text(Some(&pretty(s)));
        if s.len() > 9 {
            display.add_css_class("compact")
        } else {
            display.remove_css_class("compact")
        }
        display.set_text(&if s.is_empty() { "0".into() } else { pretty(s) });
    });
    let recall = press.clone();
    popup.connect_show(move |p| {
        let list = gtk::Box::new(Vertical, 4);
        if state.borrow().history.is_empty() {
            list.append(&Label::new(Some("Sin operaciones")))
        }
        for (s, v) in &state.borrow().history {
            let b = Button::new();
            let l = Label::new(Some(&pretty(&format!("{s} = {v}"))));
            l.set_max_width_chars(26);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Start);
            b.set_child(Some(&l));
            b.add_css_class("record");
            let (value, press, pop) = (v.clone(), recall.clone(), p.downgrade());
            b.connect_clicked(move |_| {
                if let Some(p) = pop.upgrade() {
                    p.popdown()
                }
                press('C');
                for k in value.chars() {
                    press(k)
                }
            });
            list.append(&b);
        }
        p.set_child(Some(&list));
    });
    let grid = gtk::Grid::builder()
        .row_spacing(8)
        .column_spacing(8)
        .column_homogeneous(true)
        .row_homogeneous(true)
        .margin_start(14)
        .margin_end(14)
        .margin_bottom(16)
        .build();
    body.append(&grid);
    for (i, k) in "Cp%/789*456-123+0.b=".chars().enumerate() {
        let b = match k {
            'b' => {
                let b = Button::with_label("⌫");
                b.set_tooltip_text(Some("Borrar un carácter"));
                b
            }
            'C' => Button::with_label("AC"),
            'p' => Button::with_label("( )"),
            _ => Button::with_label(&pretty(&k.to_string())),
        };
        b.set_size_request(74, 74);
        b.add_css_class(match k {
            'C' => "ac",
            '=' => "equal",
            'p' | '%' | '/' | '*' | '-' | '+' => "op",
            _ => "digit",
        });
        let action = press.clone();
        b.connect_clicked(move |_| action(k));
        grid.attach(&b, i as i32 % 4, i as i32 / 4, 1, 1)
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = win.downgrade();
    keys.connect_key_pressed(move |_, k, _, mods| {
        if mods.intersects(
            gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK,
        ) {
            return glib::Propagation::Proceed;
        }
        if k == gdk::Key::Escape {
            if popup.is_visible() {
                popup.popdown()
            } else if let Some(w) = w.upgrade() {
                w.close()
            }
        } else if let Some(key) = shortcut(k) {
            press(key)
        } else {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    });
    win.add_controller(keys);
    let quit = app.clone();
    win.connect_close_request(move |_| {
        quit.quit();
        glib::Propagation::Proceed
    });
    if bench {
        win.connect_realize(move |w| {
            let weak = w.downgrade();
            w.frame_clock().unwrap().connect_after_paint(move |_| {
                println!(
                    "Primer cuadro: {:.2} ms",
                    start.elapsed().as_secs_f64() * 1000.
                );
                let weak = weak.clone();
                glib::idle_add_local_once(move || {
                    if let Some(w) = weak.upgrade() {
                        w.close()
                    }
                });
            });
        });
    }
    win.present();
    app.run();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keypad() {
        use gdk::Key as K;
        for (k, c) in [
            (K::KP_0, '0'),
            (K::KP_9, '9'),
            (K::KP_Add, '+'),
            (K::KP_Subtract, '-'),
            (K::KP_Multiply, '*'),
            (K::KP_Divide, '/'),
            (K::KP_Enter, '='),
            (K::KP_Decimal, '.'),
            (K::BackSpace, 'b'),
        ] {
            assert_eq!(shortcut(k), Some(c))
        }
    }
}
