//! Minimal fixed-size Wayland SHM + xdg-shell engine for Calculadora-Zero.
pub mod paint;
use kbvm::{GroupIndex, Keycode, ModifierMask, lookup::LookupTable, xkb::Context};
use memmap2::MmapMut;
use paint::{Canvas, FontAtlas};
use std::{
    fs::File,
    io::{self, Write},
    os::fd::{AsFd, AsRawFd, FromRawFd},
    time::Instant,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_data_device as dd,
        wl_data_device_manager as ddm, wl_data_offer as offer, wl_data_source as ds, wl_keyboard,
        wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    },
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

type Q = QueueHandle<Window>;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Slot {
    pixels: MmapMut,
    handle: wl_buffer::WlBuffer,
    in_use: bool,
}
impl Slot {
    fn new(shm: &wl_shm::WlShm, q: &Q, w: i32, h: i32) -> io::Result<Self> {
        let bytes = w * h * 4;
        let raw = unsafe { libc::memfd_create(c"veloz-zero".as_ptr(), libc::MFD_CLOEXEC) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { File::from_raw_fd(raw) };
        file.set_len(bytes as u64)?;
        let pixels = unsafe { MmapMut::map_mut(&file)? };
        let pool = shm.create_pool(file.as_fd(), bytes, q, ());
        let handle = pool.create_buffer(0, w, h, w * 4, wl_shm::Format::Argb8888, q, ());
        pool.destroy();
        Ok(Self {
            pixels,
            handle,
            in_use: false,
        })
    }
    fn snapshot(&self, path: &str, w: i32, h: i32) -> io::Result<()> {
        let mut f = io::BufWriter::new(File::create(path)?);
        write!(f, "P6\n{w} {h}\n255\n")?;
        for p in self.pixels.as_chunks::<4>().0 {
            f.write_all(&[p[2], p[1], p[0]])?;
        }
        f.flush()
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.handle.destroy();
    }
}

pub enum Input {
    Motion,
    Button(u32, bool),
    Key(u32, String),
}

#[derive(Default)]
pub enum Action {
    #[default]
    None,
    Move,
    Min,
    Copy(String),
}

pub struct Ui {
    pub width: i32,
    pub height: i32,
    pub cursor: (i32, i32),
    pub mods: u32,
    pub quit: bool,
    pub redraw: bool,
    pub action: Action,
    pub focus: bool,
}
impl Ui {
    pub fn dirty(&mut self) {
        self.redraw = true;
    }
    pub fn ctrl(&self) -> bool {
        self.mods & 4 != 0
    }
    pub fn alt(&self) -> bool {
        self.mods & 8 != 0
    }
    pub fn super_key(&self) -> bool {
        self.mods & 64 != 0
    }
}

pub trait App {
    fn input(&mut self, u: &mut Ui, event: Input);
    fn draw(&mut self, u: &Ui, canvas: &mut Canvas);
}

pub struct Options<'a> {
    pub title: &'a str,
    pub id: &'a str,
    pub size: (i32, i32),
    pub corner_radius: i32,
    pub bench: Option<Instant>,
    pub preview: Option<(Instant, String)>,
}

struct Window {
    app: Ui,
    model: Box<dyn App>,
    font: FontAtlas,
    slots: Vec<Slot>,
    retired: Vec<Slot>,
    wm: Option<xdg_wm_base::XdgWmBase>,
    surface: Option<wl_surface::WlSurface>,
    shm: Option<wl_shm::WlShm>,
    top: Option<xdg_toplevel::XdgToplevel>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    ddm: Option<ddm::WlDataDeviceManager>,
    dd: Option<dd::WlDataDevice>,
    scale: i32,
    corner_radius: i32,
    ready: bool,
    waiting: bool,
    suspended: bool,
    event_serial: u32,
    group: u32,
    keymap_bytes: Vec<u8>,
    keymap: Option<LookupTable>,
}

impl Window {
    fn render(&mut self, q: &Q, preview: Option<&str>) -> Result<bool> {
        if !self.ready
            || self.waiting
            || self.suspended
            || !self.app.redraw
            || (self.slots.len() + self.retired.len() >= 2 && self.slots.iter().all(|s| s.in_use))
        {
            return Ok(false);
        }
        let s = self.surface.as_ref().unwrap();
        let (w, h) = (self.app.width * self.scale, self.app.height * self.scale);
        let idx = if let Some(i) = self.slots.iter().position(|b| !b.in_use) {
            i
        } else {
            self.slots
                .push(Slot::new(self.shm.as_ref().unwrap(), q, w, h)?);
            self.slots.len() - 1
        };
        let slot = &mut self.slots[idx];
        let (head, p, tail) = unsafe { slot.pixels.align_to_mut::<u32>() };
        assert!(head.is_empty() && tail.is_empty());
        let mut canvas = Canvas {
            p,
            w: self.app.width,
            h: self.app.height,
            k: self.scale,
            font: &mut self.font,
        };
        self.model.draw(&self.app, &mut canvas);
        let border = if self.app.focus { 0x333336 } else { 0x28282b };
        canvas.mask_window_corners(self.corner_radius, border);
        if let Some(path) = preview {
            slot.snapshot(path, w, h)?;
        }
        s.damage_buffer(0, 0, w, h);
        s.set_buffer_scale(self.scale);
        s.attach(Some(&slot.handle), 0, 0);
        s.frame(q, ());
        s.commit();
        self.waiting = true;
        slot.in_use = true;
        self.app.redraw = false;
        Ok(true)
    }
}

delegate_noop!(Window:ignore wl_compositor::WlCompositor);
delegate_noop!(Window:ignore wl_shm::WlShm);
delegate_noop!(Window:ignore wl_shm_pool::WlShmPool);
delegate_noop!(Window:ignore ddm::WlDataDeviceManager);
delegate_noop!(Window:ignore offer::WlDataOffer);

impl Dispatch<dd::WlDataDevice, ()> for Window {
    fn event(_: &mut Self, _: &dd::WlDataDevice, e: dd::Event, _: &(), _: &Connection, _: &Q) {
        match e {
            dd::Event::Selection { id: Some(o) } | dd::Event::Enter { id: Some(o), .. } => {
                o.destroy();
            }
            _ => (),
        }
    }
    wayland_client::event_created_child!(Window, dd::WlDataDevice, [0 => (offer::WlDataOffer, ())]);
}

impl Dispatch<ds::WlDataSource, String> for Window {
    fn event(
        _: &mut Self,
        s: &ds::WlDataSource,
        e: ds::Event,
        data: &String,
        _: &Connection,
        _: &Q,
    ) {
        match e {
            ds::Event::Send { fd, .. } => {
                let body = data.clone();
                std::thread::spawn(move || {
                    let _ = File::from(fd).write_all(body.as_bytes());
                });
            }
            ds::Event::Cancelled => s.destroy(),
            _ => (),
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Window {
    fn event(
        w: &mut Self,
        r: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &Q,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version: v,
        } = e
        {
            match interface.as_str() {
                "wl_compositor" if v >= 4 => {
                    let comp = r.bind::<wl_compositor::WlCompositor, _, _>(name, v.min(6), q, ());
                    w.surface = Some(comp.create_surface(q, ()));
                }
                "wl_data_device_manager" if v >= 3 => w.ddm = Some(r.bind(name, 3, q, ())),
                "wl_shm" => w.shm = Some(r.bind(name, 1, q, ())),
                "xdg_wm_base" => w.wm = Some(r.bind(name, v.min(6), q, ())),
                "wl_seat" if w.seat.is_none() => w.seat = Some(r.bind(name, v.min(7), q, ())),
                _ => (),
            }
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for Window {
    fn event(
        w: &mut Self,
        _: &wl_surface::WlSurface,
        e: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = e {
            let s = factor.clamp(1, 4);
            if w.scale != s {
                w.scale = s;
                w.retired.extend(w.slots.drain(..).filter(|sl| sl.in_use));
                w.app.dirty();
            }
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for Window {
    fn event(
        w: &mut Self,
        b: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        if let Some(s) = w.slots.iter_mut().find(|s| s.handle == *b) {
            s.in_use = false;
        } else {
            w.retired.retain(|slot| slot.handle != *b);
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for Window {
    fn event(
        w: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        w.waiting = false;
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Window {
    fn event(
        _: &mut Self,
        b: &xdg_wm_base::XdgWmBase,
        e: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            b.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Window {
    fn event(
        w: &mut Self,
        x: &xdg_surface::XdgSurface,
        e: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        if let xdg_surface::Event::Configure { serial } = e {
            x.ack_configure(serial);
            w.ready = true;
            w.app.dirty();
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Window {
    fn event(
        w: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        e: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        match e {
            xdg_toplevel::Event::Close => w.app.quit = true,
            xdg_toplevel::Event::Configure { states, .. } => {
                let has = |s: xdg_toplevel::State| {
                    states
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .any(|b| b == (s as u32).to_ne_bytes())
                };
                w.suspended = has(xdg_toplevel::State::Suspended);
                w.app.dirty();
            }
            _ => (),
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Window {
    fn event(w: &mut Self, s: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, q: &Q) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = e
        {
            if caps.contains(wl_seat::Capability::Pointer) && w.pointer.is_none() {
                w.pointer = Some(s.get_pointer(q, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && w.keyboard.is_none() {
                w.keyboard = Some(s.get_keyboard(q, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Window {
    fn event(
        w: &mut Self,
        _: &wl_pointer::WlPointer,
        e: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        use wl_pointer::Event::*;
        match e {
            Enter {
                surface_x,
                surface_y,
                ..
            }
            | Motion {
                surface_x,
                surface_y,
                ..
            } => {
                w.app.cursor = (surface_x as i32, surface_y as i32);
                w.model.input(&mut w.app, Input::Motion);
            }
            Leave { .. } => {
                w.app.cursor = (-1, -1);
                w.model.input(&mut w.app, Input::Motion);
            }
            Button {
                serial,
                button,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => {
                w.event_serial = serial;
                w.model.input(&mut w.app, Input::Button(button, true));
            }
            Button { button, .. } => {
                w.model.input(&mut w.app, Input::Button(button, false));
            }
            _ => (),
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Window {
    fn event(
        w: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        e: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &Q,
    ) {
        use wl_keyboard::Event::*;
        match e {
            Keymap { fd, size, .. } => {
                use std::os::unix::fs::FileExt;
                let mut bytes = vec![0; size.min(8 << 20) as usize];
                if size <= 8 << 20 && File::from(fd).read_exact_at(&mut bytes, 0).is_ok() {
                    if bytes.last() == Some(&0) {
                        bytes.pop();
                    }
                    w.keymap_bytes = bytes;
                    w.keymap = None;
                }
            }
            Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                w.app.mods = mods_depressed | mods_latched | mods_locked;
                w.group = group;
            }
            Key {
                serial,
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => {
                w.event_serial = serial;
                if w.keymap.is_none() && !w.keymap_bytes.is_empty() {
                    let ctx = Context::default();
                    if let Ok(map) = ctx.keymap_from_bytes(Vec::new(), None, &w.keymap_bytes) {
                        w.keymap = Some(map.to_builder().build_lookup_table());
                    }
                    w.keymap_bytes.clear();
                }
                let mut text = String::new();
                if let Some(t) = &w.keymap {
                    for p in t.lookup(
                        GroupIndex(w.group),
                        ModifierMask(w.app.mods),
                        Keycode::from_evdev(key),
                    ) {
                        if let Some(ch) = p.char() {
                            text.push(ch);
                        }
                    }
                }
                w.model.input(&mut w.app, Input::Key(key, text));
            }
            Enter { .. } => {
                w.app.focus = true;
                w.app.dirty();
            }
            Leave { .. } => {
                w.app.focus = false;
                w.app.mods = 0;
                w.app.dirty();
            }
            _ => (),
        }
    }
}

use wayland_client::backend::WaylandError;
fn ready<T>(
    result: std::result::Result<T, WaylandError>,
) -> std::result::Result<Option<T>, WaylandError> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(WaylandError::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn run(model: impl App + 'static, opt: Options) -> Result<()> {
    let conn = Connection::connect_to_env()?;
    let mut queue = conn.new_event_queue::<Window>();
    let q = queue.handle();
    conn.display().get_registry(&q, ());
    conn.flush()?;
    let mut w = Window {
        app: Ui {
            width: opt.size.0,
            height: opt.size.1,
            cursor: (-1, -1),
            mods: 0,
            quit: false,
            redraw: true,
            action: Action::None,
            focus: true,
        },
        model: Box::new(model),
        font: FontAtlas::new(),
        slots: vec![],
        retired: vec![],
        wm: None,
        surface: None,
        shm: None,
        top: None,
        seat: None,
        pointer: None,
        keyboard: None,
        ddm: None,
        dd: None,
        scale: 1,
        corner_radius: opt.corner_radius,
        ready: false,
        waiting: false,
        suspended: false,
        event_serial: 0,
        group: 0,
        keymap_bytes: Vec::new(),
        keymap: None,
    };
    queue.roundtrip(&mut w)?;
    if let (Some(m), Some(s)) = (&w.ddm, &w.seat) {
        w.dd = Some(m.get_data_device(s, &q, ()));
    }
    let surf = w.surface.as_ref().ok_or("Falta wl_compositor")?;
    if w.shm.is_none() {
        return Err("Falta wl_shm".into());
    }
    let xdg =
        w.wm.as_ref()
            .ok_or("Falta xdg-shell")?
            .get_xdg_surface(surf, &q, ());
    let top = xdg.get_toplevel(&q, ());
    top.set_title(opt.title.into());
    top.set_app_id(opt.id.into());
    top.set_min_size(opt.size.0, opt.size.1);
    top.set_max_size(opt.size.0, opt.size.1);
    w.top = Some(top);
    surf.commit();

    let mut finishing = false;
    loop {
        queue.dispatch_pending(&mut w)?;
        if w.app.quit {
            break;
        }
        match std::mem::take(&mut w.app.action) {
            Action::Move => {
                if let (Some(top), Some(seat)) = (&w.top, &w.seat) {
                    top._move(seat, w.event_serial);
                }
            }
            Action::Min => {
                if let Some(top) = &w.top {
                    top.set_minimized();
                }
            }
            Action::Copy(s) => {
                if let (Some(m), Some(d)) = (&w.ddm, &w.dd) {
                    let src = m.create_data_source(&q, s);
                    src.offer("text/plain;charset=utf-8".into());
                    src.offer("text/plain".into());
                    d.set_selection(Some(&src), w.event_serial);
                }
            }
            Action::None => {}
        }

        let now = Instant::now();
        let mut preview = None;
        let mut timeout_ms: i32 = -1;
        if let Some((time, p)) = &opt.preview {
            if now >= *time {
                w.app.dirty();
                preview = Some(p.as_str());
            } else {
                timeout_ms = (time.saturating_duration_since(now).as_millis() as i32).max(1);
            }
        }
        if !finishing && w.render(&q, preview)? {
            finishing = opt.bench.is_some() || preview.is_some();
        }
        let blocked = ready(conn.flush())?.is_none();
        if finishing && !blocked {
            if let Some(start) = opt.bench {
                println!("Primer cuadro: {:.2} ms", start.elapsed().as_secs_f64() * 1000.0);
            }
            break;
        }
        let Some(guard) = conn.prepare_read() else {
            continue;
        };
        let mut pfd = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN | if blocked { libc::POLLOUT } else { 0 },
            revents: 0,
        };
        if unsafe { libc::poll(&mut pfd, 1, timeout_ms) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err.into());
        }
        let closed = pfd.revents & (libc::POLLHUP | libc::POLLERR) != 0;
        if (pfd.revents & libc::POLLIN != 0 || closed) && ready(guard.read())?.is_none() && closed {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
        }
    }
    Ok(())
}
