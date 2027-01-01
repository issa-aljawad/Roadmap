//! The window as the system sees it: where it is, what's pressed, and its pixels.

use super::gfx::pixels;
use super::pen::Frame;
use super::trial;
use super::ui::{Caps, Key, Shape, Ui, mac_like};
use crate::app::{App, Ask, Button, Export, Mods, shown_name};
use crate::gfx::Pt;
#[cfg(target_os = "macos")]
use crate::look::bar_h;
use crate::space::Handle;
use crate::store::Store;
use crate::{images, script};
use skia_safe::{PictureRecorder, surfaces};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{
    ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle,
};
use winit::keyboard::{Key as Pressed, KeyCode, ModifiersState, NamedKey, PhysicalKey};
#[cfg(not(target_os = "macos"))]
use winit::window::Icon;
use winit::window::{CursorIcon, ResizeDirection, Window, WindowAttributes, WindowId};

/// What comes from outside the window; most of it, what was picked in one of the system's
/// dialogs for files.
#[derive(Debug)]
enum Told {
    /// From a screen reader.
    Access(accesskit_winit::Event),
    Images(Vec<PathBuf>, Pt, Option<String>),
    Replace(String, PathBuf),
    Export(Export, PathBuf),
}

impl From<accesskit_winit::Event> for Told {
    fn from(e: accesskit_winit::Event) -> Told {
        Told::Access(e)
    }
}

/// How near the window's edge it's resized from.
const EDGE: f64 = 5.0;

struct Shown {
    w: Arc<Window>,
    access: accesskit_winit::Adapter,
    surface: softbuffer::Surface<OwnedDisplayHandle, Arc<Window>>,
}

struct Main {
    ui: Ui,
    shown: Option<Shown>,
    proxy: EventLoopProxy<Told>,
    mods: ModifiersState,
    cursor: Option<CursorIcon>,
    title: String,
    composes: bool,
    /// Files dropped on the window, which come one by one.
    dropped: Vec<PathBuf>,
    /// Scrolling that's less than a pixel so far.
    left: Pt,
    script: Vec<String>,
    step: (usize, Option<Instant>),
    /// Why it couldn't go on.
    failed: Option<String>,
}

pub fn run() -> Result<(), String> {
    if let Ok(size) = std::env::var("ROADMAP_UNSEEN") {
        return trial::run(&size);
    }
    let say = |e: winit::error::EventLoopError| e.to_string();
    let events = EventLoop::<Told>::with_user_event().build().map_err(say)?;
    let mut main = Main {
        ui: Ui::new(App::open(Store::open())),
        shown: None,
        proxy: events.create_proxy(),
        mods: ModifiersState::empty(),
        cursor: None,
        title: String::new(),
        composes: false,
        dropped: vec![],
        left: (0.0, 0.0),
        script: script::steps(),
        step: (0, None),
        failed: None,
    };
    events.run_app(&mut main).map_err(say)?;
    main.failed.map_or(Ok(()), Err)
}

fn attributes(ui: &Ui) -> WindowAttributes {
    let s = &ui.app.store.settings;
    let size = LogicalSize::new(s.width.max(640) as f64, s.height.max(480) as f64);
    let w = Window::default_attributes()
        .with_title("Roadmap")
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(640.0, 480.0))
        .with_visible(false);
    #[cfg(target_os = "macos")]
    let w = {
        use winit::platform::macos::WindowAttributesExtMacOS;
        // Its own buttons, over what the app draws.
        w.with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_accepts_first_mouse(true)
    };
    #[cfg(not(target_os = "macos"))]
    let w = w.with_decorations(false).with_window_icon(icon());
    #[cfg(target_os = "linux")]
    let w = {
        use winit::platform::{wayland, x11};
        // What it's called in its .desktop file.
        let w = wayland::WindowAttributesExtWayland::with_name(w, "roadmap", "roadmap");
        x11::WindowAttributesExtX11::with_name(w, "roadmap", "roadmap")
    };
    w
}

#[cfg(not(target_os = "macos"))]
fn icon() -> Option<Icon> {
    let i = image::load_from_memory(include_bytes!("../../data/icons/sketch.png")).ok()?;
    let i = i.resize(128, 128, image::imageops::FilterType::Triangle);
    let (w, h) = (i.width(), i.height());
    Icon::from_rgba(i.into_rgba8().into_raw(), w, h).ok()
}

impl Main {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), String> {
        let w = events
            .create_window(attributes(&self.ui))
            .map_err(|e| e.to_string())?;
        // (Before it's shown, or screen readers miss it.)
        let access =
            accesskit_winit::Adapter::with_event_loop_proxy(events, &w, self.proxy.clone());
        // Where it was last time, when that's still on a screen.
        let s = &self.ui.app.store.settings;
        if let Some([x, y, wide, tall]) = s.placement.filter(|p| p[2] > 200 && p[3] > 200) {
            let seen = w.available_monitors().any(|m| {
                let (at, size) = (m.position(), m.size());
                let (r, b) = (at.x + size.width as i32, at.y + size.height as i32);
                x + wide - 40 > at.x && x + 40 < r && y + 10 >= at.y && y + 40 < b
            });
            if seen {
                let _ = w.request_inner_size(PhysicalSize::new(wide as u32, tall as u32));
                w.set_outer_position(PhysicalPosition::new(x, y));
            }
        }
        w.set_maximized(s.maximized);
        let w = Arc::new(w);
        let say = |e: softbuffer::SoftBufferError| e.to_string();
        let context = softbuffer::Context::new(events.owned_display_handle()).map_err(say)?;
        let surface = softbuffer::Surface::new(&context, w.clone()).map_err(say)?;
        self.shown = Some(Shown { w, access, surface });
        self.draw()?;
        if let Some(s) = &self.shown {
            s.w.set_visible(true);
            s.w.request_redraw();
        }
        if !self.script.is_empty() {
            self.step.1 = Some(Instant::now() + Duration::from_millis(1200));
        }
        Ok(())
    }

    fn scale(&self) -> f64 {
        self.shown.as_ref().map_or(1.0, |s| s.w.scale_factor())
    }

    fn draw(&mut self) -> Result<(), String> {
        let Some(s) = &mut self.shown else {
            return Ok(());
        };
        let size = s.w.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        self.ui.caps = Caps {
            maximized: s.w.is_maximized(),
            fullscreen: s.w.fullscreen().is_some(),
        };
        let k = s.w.scale_factor();
        let say = |e: softbuffer::SoftBufferError| e.to_string();
        s.surface.resize(w, h).map_err(say)?;
        let mut to = s.surface.buffer_mut().map_err(say)?;
        paint(&mut self.ui, &mut to, (size.width, size.height), k);
        s.w.pre_present_notify();
        to.present().map_err(say)?;
        s.access.update_if_active(|| self.ui.tree(k));
        Ok(())
    }

    /// Brings the window up to date with what happened.
    fn settle(&mut self, events: &ActiveEventLoop) {
        for ask in std::mem::take(&mut self.ui.asks) {
            self.ask(ask);
        }
        for f in std::mem::take(&mut self.ui.frames) {
            let Some(s) = &self.shown else { continue };
            match f {
                Frame::Move => {
                    let _ = s.w.drag_window();
                }
                Frame::Minimize => s.w.set_minimized(true),
                Frame::Maximize => s.w.set_maximized(!s.w.is_maximized()),
                Frame::Close => events.exit(),
            }
        }
        let Some(s) = &self.shown else { return };
        let title = format!("{} – Roadmap", shown_name(&self.ui.app.doc.name));
        if title != self.title {
            s.w.set_title(&title);
            self.title = title;
        }
        let at = self.ui.typing_at();
        if at.is_some() != self.composes {
            self.composes = at.is_some();
            s.w.set_ime_allowed(self.composes);
        }
        if let Some(r) = at {
            let k = s.w.scale_factor();
            let size = PhysicalSize::new(1.0, r.h * k);
            s.w.set_ime_cursor_area(PhysicalPosition::new(r.x * k, r.y * k), size);
        }
        let shape = self.edge().map_or_else(
            || match self.ui.cursor() {
                Shape::Arrow => CursorIcon::Default,
                Shape::Hand => CursorIcon::Pointer,
                Shape::Move => CursorIcon::Move,
                Shape::Cross => CursorIcon::Crosshair,
                Shape::No => CursorIcon::NotAllowed,
                Shape::Text => CursorIcon::Text,
                Shape::Resize(h) => match (h.left() || h.right(), h.top() || h.bottom()) {
                    (true, false) => CursorIcon::EwResize,
                    (false, _) => CursorIcon::NsResize,
                    _ if matches!(h, Handle::NW | Handle::SE) => CursorIcon::NwseResize,
                    _ => CursorIcon::NeswResize,
                },
            },
            CursorIcon::from,
        );
        if self.cursor != Some(shape) {
            self.cursor = Some(shape);
            s.w.set_cursor(shape);
        }
        if self.ui.dirty {
            s.w.request_redraw();
        }
    }

    /// The edge of the window that's pointed at, to resize it by. (On a Mac the system
    /// sees to that.)
    fn edge(&self) -> Option<ResizeDirection> {
        let s = self.shown.as_ref()?;
        if cfg!(target_os = "macos") || self.ui.caps.maximized || self.ui.caps.fullscreen {
            return None;
        }
        let (x, y) = self.ui.pointer()?;
        let size = s.w.inner_size().to_logical::<f64>(s.w.scale_factor());
        let side = |at: f64, all: f64, near: f64| (at < near) as i32 - (at >= all - near) as i32;
        if side(x, size.width, EDGE) == 0 && side(y, size.height, EDGE) == 0 {
            return None;
        }
        // Corners are easier to hit than sides.
        let wide = EDGE * 3.0;
        use ResizeDirection::*;
        Some(
            match (side(x, size.width, wide), side(y, size.height, wide)) {
                (1, 1) => NorthWest,
                (-1, 1) => NorthEast,
                (1, -1) => SouthWest,
                (-1, -1) => SouthEast,
                (1, _) => West,
                (-1, _) => East,
                (_, 1) => North,
                _ => South,
            },
        )
    }

    fn mods(&self) -> Mods {
        let m = self.mods;
        Mods {
            ctrl: if cfg!(target_os = "macos") {
                m.super_key()
            } else {
                m.control_key()
            },
            shift: m.shift_key(),
        }
    }

    // ---------- Files ----------

    /// Asks for files, or opens one. The system's dialogs run on a thread of their own, so
    /// the window stays alive behind them; but a Mac wants them on the main one.
    fn ask(&mut self, ask: Ask) {
        if let Ask::Open(p) = &ask {
            open(p);
            return;
        }
        let proxy = self.proxy.clone();
        let mut dialog = rfd::FileDialog::new();
        if let Some(s) = &self.shown {
            dialog = dialog.set_parent(&*s.w);
        }
        let show = move || {
            let pictures = |title: &str, d: rfd::FileDialog| {
                d.set_title(title).add_filter("Pictures", &images::KINDS)
            };
            let done = match ask {
                Ask::PickImages { at, link } => pictures("Add Pictures", dialog)
                    .pick_files()
                    .map(|f| Told::Images(f, at, link)),
                Ask::ReplaceImage(id) => pictures("Replace Picture", dialog)
                    .pick_file()
                    .map(|f| Told::Replace(id, f)),
                Ask::Save { what, name } => {
                    let (title, kind, ext) = what.dialog();
                    dialog
                        .set_title(title)
                        .set_file_name(name)
                        .add_filter(kind, &[ext])
                        .save_file()
                        .map(|f| Told::Export(what, f))
                }
                _ => None,
            };
            if let Some(d) = done {
                let _ = proxy.send_event(d);
            }
        };
        if cfg!(target_os = "macos") {
            show();
        } else {
            std::thread::spawn(show);
        }
    }

    /// Does the next step of `ROADMAP_SCRIPT`.
    fn script_step(&mut self, events: &ActiveEventLoop) {
        let (n, due) = self.step;
        if due.is_none_or(|t| t > Instant::now()) {
            return;
        }
        let Some(step) = self.script.get(n) else {
            self.step.1 = None;
            return;
        };
        let size = self
            .shown
            .as_ref()
            .map(|s| (s.w.inner_size(), s.w.scale_factor()));
        let (size, k) = size.unwrap_or_default();
        if !trial::step(&mut self.ui, step, (size.width, size.height), k) {
            events.exit();
        }
        self.step = (n + 1, Some(Instant::now() + Duration::from_millis(500)));
    }
}

/// Draws the window into `to`, `size` across and down, `k` pixels to a unit. What's drawn
/// is worked out once, and then put into pixels in strips, side by side on the processor.
pub fn paint(ui: &mut Ui, to: &mut [u32], (w, h): (u32, u32), k: f64) {
    let mut rec = PictureRecorder::new();
    let c = rec.begin_recording(skia_safe::Rect::from_wh(w as f32, h as f32), false);
    c.scale((k as f32, k as f32));
    ui.paint(c, w as f64 / k, h as f64 / k);
    let Some(all) = rec.finish_recording_as_picture(None) else {
        return;
    };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let strips = cores.saturating_sub(1).clamp(1, 8) as u32;
    let tall = h.div_ceil(strips);
    std::thread::scope(|s| {
        for (n, rows) in to.chunks_mut((tall * w) as usize).enumerate() {
            let all = &all;
            s.spawn(move || {
                let rows_h = rows.len() as u32 / w;
                // SAFETY: a pixel is four bytes, and bytes can be anything.
                let bytes = unsafe {
                    std::slice::from_raw_parts_mut(rows.as_mut_ptr().cast::<u8>(), rows.len() * 4)
                };
                let info = pixels(w, rows_h);
                if let Some(mut s) = surfaces::wrap_pixels(&info, bytes, None, None) {
                    let c = s.canvas();
                    c.translate((0.0, -((n as u32 * tall) as f32)));
                    c.draw_picture(all, None, None);
                }
            });
        }
    });
}

/// Shows a file or folder in the program for it.
fn open(p: &std::path::Path) {
    let with = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(with).arg(p).spawn() {
        eprintln!("{} couldn’t be opened: {e}", p.display());
    }
}

/// Windows' code for a key, which is what the app knows them by. Letters go by what's on
/// the key; when that's not Latin, by where the key is.
fn code(key: &Pressed, at: &PhysicalKey) -> u32 {
    match key {
        Pressed::Named(n) => {
            return match n {
                NamedKey::Backspace => 0x08,
                NamedKey::Tab => 0x09,
                NamedKey::Enter => 0x0D,
                NamedKey::Escape => 0x1B,
                NamedKey::Space => 0x20,
                NamedKey::End => 0x23,
                NamedKey::Home => 0x24,
                NamedKey::ArrowLeft => 0x25,
                NamedKey::ArrowUp => 0x26,
                NamedKey::ArrowRight => 0x27,
                NamedKey::ArrowDown => 0x28,
                NamedKey::Delete => 0x2E,
                NamedKey::F2 => 0x71,
                NamedKey::F9 => 0x78,
                NamedKey::F10 => 0x79,
                NamedKey::ContextMenu => 0x5D,
                _ => 0,
            };
        }
        Pressed::Character(s) => {
            let c = s.chars().next().unwrap_or(' ').to_ascii_uppercase();
            match c {
                'A'..='Z' | '0'..='9' => return c as u32,
                '/' => return 0xBF,
                '+' | '=' => return 0xBB,
                '-' | '_' => return 0xBD,
                _ => {}
            }
        }
        _ => {}
    }
    use KeyCode::*;
    let PhysicalKey::Code(k) = at else { return 0 };
    let letters = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    let digits = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    if let Some(n) = letters.iter().position(|l| l == k) {
        return 0x41 + n as u32;
    }
    if let Some(n) = digits.iter().position(|l| l == k) {
        return 0x30 + n as u32;
    }
    match k {
        Slash => 0xBF,
        Equal => 0xBB,
        Minus => 0xBD,
        _ => 0,
    }
}

impl ApplicationHandler<Told> for Main {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.shown.is_none()
            && let Err(e) = self.open(events)
        {
            self.failed = Some(e);
            events.exit();
        }
    }

    fn new_events(&mut self, events: &ActiveEventLoop, _: StartCause) {
        self.script_step(events);
    }

    fn user_event(&mut self, _: &ActiveEventLoop, p: Told) {
        let a = &mut self.ui.app;
        match p {
            Told::Images(files, at, link) => a.add_images(&files, at, link),
            Told::Replace(id, file) => a.replace_image(&id, &file),
            Told::Export(what, path) => a.export(what, &path),
            Told::Access(e) => {
                use accesskit_winit::WindowEvent::{ActionRequested, InitialTreeRequested};
                let k = self.scale();
                match (e.window_event, &mut self.shown) {
                    (InitialTreeRequested, Some(s)) => {
                        s.access.update_if_active(|| self.ui.tree(k))
                    }
                    (ActionRequested(r), _) => self.ui.asked(&r),
                    _ => {}
                }
                return;
            }
        }
        a.refresh = true;
        self.ui.settle();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        if let Some(s) = &mut self.shown {
            s.access.process_event(&s.w, &e);
        }
        let k = self.scale();
        let button = |b: MouseButton| match b {
            MouseButton::Left => Some(Button::Left),
            MouseButton::Right => Some(Button::Right),
            MouseButton::Middle => Some(Button::Middle),
            _ => None,
        };
        match e {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.draw() {
                    eprintln!("The window couldn’t be drawn: {e}");
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.ui.dirty = true;
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::CursorMoved { position: p, .. } => self.ui.moved((p.x / k, p.y / k)),
            WindowEvent::CursorLeft { .. } => self.ui.left(),
            WindowEvent::MouseInput {
                state, button: b, ..
            } => {
                let (Some(at), Some(b)) = (self.ui.pointer(), button(b)) else {
                    return;
                };
                if state == ElementState::Released {
                    self.ui.released(at, b);
                } else if let (Some(d), Button::Left, Some(s)) = (self.edge(), b, &self.shown) {
                    let _ = s.w.drag_resize_window(d);
                } else {
                    let m = self.mods();
                    self.ui.pressed(at, b, m);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let m = self.mods();
                match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        let notch = |v: f32| (v * 120.0).round() as i32;
                        if y != 0.0 {
                            self.ui.wheel(notch(y), false, m);
                        } else {
                            self.ui.wheel(-notch(x), true, m);
                        }
                    }
                    // A touchpad: as far as the fingers went.
                    MouseScrollDelta::PixelDelta(d) => {
                        self.left.0 += d.x / k;
                        self.left.1 += d.y / k;
                        let (x, y) = (self.left.0.trunc(), self.left.1.trunc());
                        self.left = (self.left.0 - x, self.left.1 - y);
                        if x != 0.0 {
                            self.ui.wheel(-x as i32, true, m);
                        }
                        // (A whole notch would be a mouse's, which zooms.)
                        let y = y as i32;
                        let y = if y % 120 == 0 && y != 0 { y + 1 } else { y };
                        if y != 0 {
                            self.ui.wheel(y, false, m);
                        }
                    }
                }
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let by = (1.0 + delta).max(0.2).ln() / 1.12f64.ln() * 120.0;
                let m = Mods {
                    ctrl: true,
                    shift: false,
                };
                self.ui.wheel(by.round() as i32, false, m);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mac = cfg!(target_os = "macos");
                let key = Key {
                    code: code(&event.logical_key, &event.physical_key),
                    mods: self.mods(),
                    alt: self.mods.alt_key(),
                    // Ctrl on a Mac isn't for typing either.
                    text: event
                        .text
                        .filter(|_| !(mac && self.mods.control_key()))
                        .map(|t| t.to_string()),
                };
                if mac_like() && key.mods.ctrl && key.code == 'W' as u32 {
                    events.exit();
                }
                self.ui.key(&key);
            }
            WindowEvent::Ime(Ime::Preedit(s, _)) => self.ui.composing(&s),
            WindowEvent::Ime(Ime::Commit(s)) => self.ui.composed(&s),
            WindowEvent::DroppedFile(p) => self.dropped.push(p),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if !self.dropped.is_empty() {
            let files = std::mem::take(&mut self.dropped);
            self.ui.drop_files(&files);
        }
        // (The system puts its buttons back whenever something changes in the window.)
        #[cfg(target_os = "macos")]
        if let Some(s) = self.shown.as_ref().filter(|_| !self.ui.caps.fullscreen) {
            super::mac::place_buttons(&s.w, bar_h(self.ui.app.pal.theme));
        }
        let next = self.ui.clock().into_iter().chain(self.step.1).min();
        self.settle(events);
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(s) = self.shown.take() {
            let set = &mut self.ui.app.store.settings;
            set.maximized = s.w.is_maximized();
            let size = s.w.inner_size();
            if let Ok(at) = s.w.outer_position()
                && !set.maximized
                && !s.w.is_minimized().unwrap_or(false)
            {
                set.placement = Some([at.x, at.y, size.width as i32, size.height as i32]);
            }
        }
        self.ui.finish();
    }
}
