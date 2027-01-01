//! What the window's controls are drawn with, and the places that can be pressed, noted
//! down as they're drawn.

use super::gfx::Gfx;
use super::icons;
use super::layout::Layout;
use crate::app::{BarMore, Cmd};
use crate::gfx::{Pt, Rect, Rgb, mix};
use crate::look::BTN;
use crate::text::{How, Rich, label};
use crate::theme::{Palette, Theme};
use std::cell::{Cell, RefCell};

/// Things only the window itself can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Move,
    Minimize,
    Maximize,
    Close,
}

/// The menus that open from buttons.
#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    Main,
    Card,
    View,
    /// For a roadmap in the list.
    Map(String),
    /// For what the right button was pressed on.
    Context,
}

/// What pressing something does.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// It only keeps the press from what's under it.
    Nothing,
    Do(Cmd),
    Bar(BarMore),
    Menu(Menu),
    /// Opens a roadmap.
    Map(String),
    /// A row of Spotlight.
    Spot(usize),
    Undo,
    /// Closes the dialog; true for its main button.
    Answer(bool),
    /// A row of the open menu.
    Item(Vec<usize>),
    /// The text box.
    Field,
    Frame(Frame),
}

/// A place in the window that can be pressed.
#[derive(Clone, Debug)]
pub struct Zone {
    /// As much of it as can be seen.
    pub r: Rect,
    pub whole: Rect,
    pub act: Act,
    pub tip: String,
    /// What it's called, and the keys that do the same.
    pub name: String,
    pub keys: String,
    /// Is what it does in effect? None for what only does something.
    pub on: Option<bool>,
    /// It's in a list that can be scrolled.
    pub listed: bool,
}

/// How a button looks when it's left alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Flat,
    /// What it does is in effect.
    On,
    /// The main one.
    Main,
    Plain,
    Filled(Rgb),
}

pub struct Pen<'a> {
    pub g: &'a Gfx<'a>,
    pub p: Palette,
    /// What's being pointed at, and whether it's held down.
    pub hot: Option<Rect>,
    pub held: bool,
    /// Where in the window what's drawn now starts.
    pub off: Cell<Pt>,
    /// What's drawn now is cut off outside this (in the window).
    pub cut: Cell<Option<Rect>>,
    pub zones: RefCell<Vec<Zone>>,
}

impl Pen<'_> {
    /// Draws with everything moved by `by`.
    pub fn moved(&self, by: Pt, f: impl FnOnce()) {
        let before = self.off.get();
        self.off.set((before.0 + by.0, before.1 + by.1));
        self.g.moved(by, f);
        self.off.set(before);
    }

    fn in_window(&self, r: &Rect) -> Rect {
        let (x, y) = self.off.get();
        Rect::new(r.x + x, r.y + y, r.w, r.h)
    }

    /// Draws a list in `r` that's scrolled down by `by`.
    pub fn scrolled(&self, r: &Rect, by: f64, f: impl FnOnce()) {
        let before = self.cut.replace(Some(self.in_window(r)));
        self.g.clip(r, || self.moved((r.x, r.y - by), f));
        self.cut.set(before);
    }

    /// Makes `r` do `act` when it's pressed.
    pub fn zone(&self, r: &Rect, act: Act, tip: &str) {
        let whole = self.in_window(r);
        let mut r = whole;
        if let Some(c) = self.cut.get() {
            let (x, y) = (r.x.max(c.x), r.y.max(c.y));
            r = Rect::new(
                x,
                y,
                r.right().min(c.right()) - x,
                r.bottom().min(c.bottom()) - y,
            );
            if r.w <= 0.0 || r.h <= 0.0 {
                // (Nothing's pointed at in a place without size.)
                r = Rect::default();
            }
        }
        // "Zoom in (Ctrl++)" is a name and its keys.
        let (name, keys) = match tip.split_once(" (") {
            Some((name, keys)) => (name, keys.strip_suffix(')').unwrap_or(keys)),
            None => (tip, ""),
        };
        self.zones.borrow_mut().push(Zone {
            r,
            whole,
            act,
            tip: tip.to_string(),
            name: name.to_string(),
            keys: keys.to_string(),
            on: None,
            listed: self.cut.get().is_some(),
        });
    }

    /// Calls what was just drawn `name`, for those who can't see it.
    pub fn named(&self, name: &str) {
        if let Some(z) = self.zones.borrow_mut().last_mut() {
            z.name = name.to_string();
        }
    }

    /// Says whether what the button just drawn does is in effect.
    pub fn is_on(&self, on: bool) {
        if let Some(z) = self.zones.borrow_mut().last_mut() {
            z.on = Some(on);
        }
    }

    fn is_hot(&self, r: &Rect) -> bool {
        // What's partly cut off is noted as what's left of it.
        let r = self.in_window(r);
        self.hot.is_some_and(|h| {
            h.x >= r.x && h.y >= r.y && h.right() <= r.right() && h.bottom() <= r.bottom()
        })
    }

    /// Text on one line, `mid` being its middle's height; gives its width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        s: &str,
        size: f64,
        strong: bool,
        c: Rgb,
        x: f64,
        mid: f64,
        max: Option<f64>,
    ) -> f64 {
        let l = label(s, size, strong, max);
        l.paint(self.g, (x, mid - l.h / 2.0), c, 1.0);
        l.w
    }

    /// The same, `x` being its middle.
    pub fn centred(&self, s: &str, size: f64, strong: bool, c: Rgb, x: f64, mid: f64) {
        let l = label(s, size, strong, None);
        l.paint(self.g, (x - l.w / 2.0, mid - l.h / 2.0), c, 1.0);
    }

    pub fn icon(&self, name: &str, at: Pt, size: f64, c: Rgb, a: f64) {
        icons::draw(self.g, name, at, size, c, a);
    }

    /// A panel floating over the canvas.
    pub fn panel(&self, r: &Rect) {
        self.boxed(
            r,
            self.p.radius,
            self.p.panel,
            self.p.panel_edge,
            self.p.edge_w,
        );
        self.zone(r, Act::Nothing, "");
    }

    /// The shadow of something over everything else.
    pub fn shade(&self, r: &Rect, depth: f64) {
        if self.p.theme == Theme::Bold {
            let r = Rect::new(r.x + 5.0, r.y + 5.0, r.w, r.h);
            self.g.fill_rect(&r, self.p.fg, 1.0);
        } else {
            self.g.shadow(r, self.p.radius, depth, self.p.dark);
        }
    }

    /// A box with its edge inside `r`.
    pub fn boxed(&self, r: &Rect, rad: f64, fill: Rgb, edge: Rgb, w: f64) {
        self.g.fill_round(r, rad, fill, 1.0);
        if w > 0.0 {
            let half = w / 2.0;
            self.g
                .stroke_round(&r.grow(-half), (rad - half).max(0.0), edge, 1.0, w);
        }
    }

    /// A button without what's on it; gives the colour for that.
    pub fn button(&self, r: &Rect, look: Look, act: Act, tip: &str) -> Rgb {
        let p = &self.p;
        let bold = p.theme == Theme::Bold;
        let rad = p.btn_radius;
        let hot = self.is_hot(r);
        // What's put over it while it's pointed at, and while it's held down.
        let (over, a) = match (look, bold) {
            (Look::Main, _) => (p.on_add, if self.held { 0.22 } else { 0.12 }),
            (Look::Plain, _) => (p.fg, if self.held { 0.22 } else { 0.12 }),
            (_, true) => (p.canvas, if self.held { 1.0 } else { 0.9 }),
            _ => (p.fg, if self.held { 0.12 } else { 0.07 }),
        };
        let (fill, ink) = match look {
            Look::Flat => (None, p.fg),
            Look::On => (Some(p.on), p.on_fg),
            Look::Main => (Some(p.add), p.on_add),
            Look::Plain => (Some(mix(p.fg, p.panel, 0.06)), p.fg),
            Look::Filled(c) => (Some(c), p.fg),
        };
        if let Some(c) = fill {
            self.g.fill_round(r, rad, c, 1.0);
        }
        // (Yellow on black would hide what's drawn in white.)
        let hides = bold && look == Look::On;
        if hot && !hides {
            self.g.fill_round(r, rad, over, a);
        }
        let edge = match look {
            Look::Main if bold => Some((p.fg, 3.0)),
            Look::Plain => Some((p.panel_edge, p.edge_w)),
            _ => None,
        };
        if let Some((c, w)) = edge {
            self.g
                .stroke_round(&r.grow(-w / 2.0), (rad - w / 2.0).max(0.0), c, 1.0, w);
        }
        self.zone(r, act, tip);
        ink
    }

    /// A square button with an icon on it.
    pub fn tool(&self, r: &Rect, name: &str, size: f64, on: bool, act: Act, tip: &str) {
        let look = if on { Look::On } else { Look::Flat };
        let state = matches!(
            act,
            Act::Do(Cmd::SetTool(_) | Cmd::ToggleDone | Cmd::ToggleLock | Cmd::Show(_))
        );
        let ink = self.button(r, look, act, tip);
        if state {
            self.is_on(on);
        }
        self.icon(name, (r.x + r.w / 2.0, r.mid_y()), size, ink, 1.0);
    }

    /// The same, `BTN` across, its top left at `x`, `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn small(&self, x: f64, y: f64, name: &str, size: f64, on: bool, act: Act, tip: &str) {
        self.tool(&Rect::new(x, y, BTN, BTN), name, size, on, act, tip);
    }

    /// A button that can't be used now.
    pub fn off(&self, r: &Rect, name: &str, size: f64) {
        self.icon(name, (r.x + r.w / 2.0, r.mid_y()), size, self.p.fg, 0.35);
        self.zone(r, Act::Nothing, "");
    }
}

/// Text that wraps to `w`.
pub fn words(s: &str, size: f64, w: f64) -> Layout {
    let t = Theme::now();
    let rtl = crate::text::rtl(s);
    let size = t.size_for(crate::look::size(t, size), rtl);
    Layout::new(
        &Rich::plain(s),
        &How {
            size,
            strong: false,
            code: size,
            w,
            cut: false,
            rtl,
        },
    )
}
