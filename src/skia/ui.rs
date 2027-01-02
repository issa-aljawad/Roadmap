//! What the window does with the mouse and the keys, and when it's drawn. It knows nothing
//! of the system it's on (that's in `window`), so it can be tried out in tests.

use super::draw::canvas_rect;
use super::field::{Field, Go};
use super::gfx::Gfx;
use super::layout::Layout;
use super::pen::{Act, Frame, Menu, Pen, Zone};
use super::tab::{On, find};
use crate::app::{App, Ask, BarMore, Button, Cmd, Cursor, Dialog, Mods, Panel, Row};
use crate::clip;
use crate::gfx::{Pt, Rect};
use crate::look::{map_menu, shortcut};
use crate::model::CardKind;
use crate::space::Handle;
use skia_safe::Canvas;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Is it like on a Mac: with ⌘ for shortcuts, and the window's buttons at the left?
/// (`ROADMAP_LIKE_MAC=1` shows what that looks like elsewhere.)
pub fn mac_like() -> bool {
    static LIKE: OnceLock<bool> = OnceLock::new();
    *LIKE
        .get_or_init(|| cfg!(target_os = "macos") || std::env::var_os("ROADMAP_LIKE_MAC").is_some())
}

/// Keys as they're called on this system.
pub fn keys_shown(s: &str) -> String {
    if !mac_like() {
        return s.to_string();
    }
    if s == "Del" {
        return "⌫".into();
    }
    s.replace("Ctrl+Shift+", "⇧⌘")
        .replace("Ctrl+", "⌘")
        .replace("Shift+", "⇧")
        .replace("Alt+", "⌥")
        .replace("Del)", "⌫)")
}

/// Keys that only this window has (see `look::SHORTCUTS`).
pub const MORE_KEYS: (&str, &[(&str, &str)]) = (
    "Without the mouse",
    &[
        ("From card to card", "Alt+Arrow keys"),
        ("Go round the buttons", "Tab, Shift+Tab"),
        ("Use the button you're on", "Enter"),
        ("The selected card's menu", "Shift+F10"),
    ],
);

/// What has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Canvas,
    Title,
    Body,
    Spot,
    Name,
}

/// The pointer's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Arrow,
    Hand,
    Move,
    Cross,
    No,
    Text,
    Resize(Handle),
}

/// What the window is like now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps {
    pub maximized: bool,
    pub fullscreen: bool,
}

/// A key pressed: Windows' code for it, and the text it types.
#[derive(Clone, Debug, Default)]
pub struct Key {
    pub code: u32,
    /// Ctrl, or ⌘ on a Mac; and Shift.
    pub mods: Mods,
    pub alt: bool,
    pub text: Option<String>,
}

/// An open menu.
pub struct Open {
    pub rows: Vec<Row>,
    /// The row pointed at in each menu, from the first one on.
    pub path: Vec<usize>,
    /// How many menus are open from it.
    pub opened: usize,
    /// What it was opened from.
    pub at: Rect,
}

impl Open {
    /// The rows of the menu `level` deep.
    fn rows(&self, level: usize) -> &[Row] {
        self.rows_of(&self.path[..level.min(self.path.len())])
    }

    /// The rows of the menu that `path` opens.
    pub fn rows_of(&self, path: &[usize]) -> &[Row] {
        let mut rows = &self.rows[..];
        for n in path {
            match rows.get(*n) {
                Some(Row::Sub(_, more)) => rows = more,
                _ => break,
            }
        }
        rows
    }
}

/// The list that can be scrolled.
#[derive(Default)]
pub struct List {
    pub name: &'static str,
    pub by: f64,
    pub most: f64,
    /// Where it is in the window.
    pub r: Rect,
    pub drawn: bool,
}

/// Where the text with the caret is in the window.
pub struct Geo {
    pub l: Rc<Layout>,
    pub at: Pt,
    pub zoom: f64,
    pub caret: Rect,
}

/// What's held down.
enum Held {
    Nothing,
    /// A button (where, what it does).
    Zone(Rect, Act),
    /// Selecting text.
    Text,
    Canvas,
}

/// The clocks that are running.
#[derive(Default)]
struct Clocks {
    save: Option<Instant>,
    toast: Option<(u32, Instant)>,
    blink: Option<Instant>,
}

pub struct Ui {
    pub app: App,
    pub caps: Caps,
    pub focus: Focus,
    pub field: Field,
    /// The text in the box, with what's being composed.
    pub shown: String,
    pub blink: bool,
    pub geo: Option<Geo>,
    /// How far a long line in a box is pushed to the left.
    pub slide: f64,
    pub menu: Option<Open>,
    pub list: List,
    /// Keep Spotlight's picked row in sight.
    pub follow: bool,
    /// What the window has to do.
    pub asks: Vec<Ask>,
    pub frames: Vec<Frame>,
    /// It needs drawing again.
    pub dirty: bool,
    /// The control the keys are on, when it isn't the canvas or a text box.
    pub on: Option<On>,
    /// Show where that is: the keys were used last, and not the mouse.
    pub ring: bool,
    /// The panel the keys have to go into once it's drawn.
    pub enter: Option<Panel>,
    /// A row of Spotlight was picked with the arrows.
    pub rows_used: bool,
    had_dialog: bool,
    pub size: Pt,
    pub zones: Vec<Zone>,
    /// Where the pointer is, when it's in the window.
    at: Option<Pt>,
    hot: Option<usize>,
    held: Held,
    clicks: (Option<Instant>, Pt, u32),
    /// What's being pointed at, and since when.
    tip: Option<(String, Rect, Instant)>,
    clocks: Clocks,
}

const TIP_WAIT: Duration = Duration::from_millis(700);
const BLINK: Duration = Duration::from_millis(530);

impl Ui {
    pub fn new(app: App) -> Ui {
        Ui {
            app,
            caps: Caps::default(),
            focus: Focus::Canvas,
            field: Field::default(),
            shown: String::new(),
            blink: true,
            geo: None,
            slide: 0.0,
            menu: None,
            list: List::default(),
            follow: false,
            asks: vec![],
            frames: vec![],
            dirty: true,
            on: None,
            ring: false,
            enter: None,
            rows_used: false,
            had_dialog: false,
            size: (0.0, 0.0),
            zones: vec![],
            at: None,
            hot: None,
            held: Held::Nothing,
            clicks: (None, (0.0, 0.0), 0),
            tip: None,
            clocks: Clocks::default(),
        }
    }

    // ---------- Drawing ----------

    /// Draws the window, `w` by `h`.
    pub fn paint(&mut self, c: &Canvas, w: f64, h: f64) {
        self.size = (w, h);
        let theme = self.app.pal.theme;
        let r = canvas_rect(theme, w, h);
        self.app.resized(r.w, r.h);
        self.app.tick();
        // What's under the toolbars and lists is known once they've been drawn.
        for _ in 0..3 {
            let floats = self.frame(c, w, h, &r);
            if self.app.floats == floats {
                break;
            }
            self.app.floats = floats;
        }
        self.app.redraw = false;
        self.app.refresh = false;
        self.dirty = self.app.moving();
        // What's under the pointer may have moved away, and what the keys were on.
        self.aim();
        if self.on_now().is_none() {
            self.on = None;
        }
        self.enter_panel();
    }

    fn frame(&mut self, c: &Canvas, w: f64, h: f64, r: &Rect) -> Vec<Rect> {
        let g = Gfx { c };
        self.geo = None;
        self.list.drawn = false;
        let hot = self.hot.and_then(|n| self.zones.get(n)).map(|z| z.r);
        let (hot, held) = match &self.held {
            Held::Nothing => (hot, false),
            // Something held stays lit only while it's pointed at, and nothing else is.
            Held::Zone(z, _) => (hot.filter(|h| h == z), true),
            _ => (None, false),
        };
        let d = Pen {
            g: &g,
            p: self.app.pal,
            hot,
            held,
            off: Cell::default(),
            cut: Cell::default(),
            zones: RefCell::default(),
        };
        g.clip(r, || g.moved((r.x, r.y), || self.app.paint(&g)));
        // The strip at the top is under the lists that open from it.
        self.title_bar(&d, w);
        let mut floats = vec![];
        g.clip(r, || {
            d.moved((r.x, r.y), || floats = self.overlay(&d));
        });
        if r.bottom() < h {
            self.bottom_bar(&d, w, h);
        }
        self.dialog(&d, w, h);
        self.ring_view(&d);
        self.menu(&d, w, h);
        self.tip_view(&d, w, h);
        self.zones = d.zones.take();
        floats
    }

    /// A line round the control the keys are on.
    fn ring_view(&self, d: &Pen) {
        let Some(on) = self.on.as_ref().filter(|_| self.ring) else {
            return;
        };
        let zones = d.zones.borrow();
        let Some(z) = find(&zones, on).map(|n| &zones[n]).filter(|z| z.r.w > 0.0) else {
            return;
        };
        // Inside what has no room around it.
        let by = if z.listed || z.r.y < 4.0 { -1.0 } else { 2.0 };
        let (r, p) = (z.r.grow(by), &d.p);
        let rad = if p.btn_radius > 0.0 {
            p.btn_radius + by
        } else {
            0.0
        };
        d.g.stroke_round(&r, rad + 2.0, p.panel, 1.0, 5.0);
        d.g.stroke_round(&r, rad, p.select, 1.0, 2.0);
    }

    pub fn caret_shown(&self) -> usize {
        self.field.caret + self.field.composing.len()
    }

    /// What to say about what's pointed at, and where that is; once it's been long enough.
    pub fn tip_shown(&self) -> Option<(String, Rect)> {
        let (s, r, since) = self.tip.as_ref()?;
        (since.elapsed() >= TIP_WAIT).then(|| (s.clone(), *r))
    }

    /// Where the caret is, for the system's input methods; None when nothing's typed in.
    pub fn typing_at(&self) -> Option<Rect> {
        (self.focus != Focus::Canvas)
            .then(|| self.geo.as_ref().map(|g| g.caret))
            .flatten()
    }

    // ---------- Keeping up ----------

    pub fn canvas(&self) -> Rect {
        canvas_rect(self.app.pal.theme, self.size.0, self.size.1)
    }

    /// Does what the app asked for, and starts the clocks it needs.
    pub fn settle(&mut self) {
        let now = Instant::now();
        for ask in std::mem::take(&mut self.app.asks) {
            let (focus, all) = match ask {
                Ask::FocusCanvas => (Focus::Canvas, false),
                Ask::FocusTitle { all } => (Focus::Title, all),
                Ask::FocusBody => (Focus::Body, false),
                Ask::FocusSpot => (Focus::Spot, false),
                other => {
                    self.asks.push(other);
                    continue;
                }
            };
            // Only what's being typed has a box: the rest of the card is drawn.
            if let (Focus::Title | Focus::Body, Some(e)) = (focus, &mut self.app.editor) {
                e.in_body = focus == Focus::Body;
                self.app.redraw = true;
            }
            // A dialog has the keyboard to itself.
            if self.app.dialog.is_none() {
                self.focus_on(focus, all);
            }
        }
        // A question starts at its safe answer; a name, at its text box.
        if self.had_dialog != self.app.dialog.is_some() {
            self.had_dialog = !self.had_dialog;
            let asks = matches!(&self.app.dialog, Some(d) if !matches!(d, Dialog::Name { .. }));
            self.on = asks.then_some((Act::Answer(false), 0));
        }
        match &self.app.dialog {
            Some(Dialog::Name { .. }) if self.focus != Focus::Name => {
                self.focus_on(Focus::Name, true)
            }
            Some(Dialog::Name { .. }) => {}
            Some(_) => self.focus = Focus::Canvas,
            None if self.focus == Focus::Name => self.focus = Focus::Canvas,
            None => {}
        }
        if self.app.save_due && self.clocks.save.is_none() {
            self.clocks.save = Some(now + Duration::from_millis(500));
        }
        let toast = self.app.toast.as_ref().map(|t| (t.n, t.undo));
        match toast {
            Some((n, _)) if self.clocks.toast.is_some_and(|t| t.0 == n) => {}
            Some((n, undo)) => {
                let wait = Duration::from_secs(if undo { 6 } else { 4 });
                self.clocks.toast = Some((n, now + wait));
            }
            None => self.clocks.toast = None,
        }
        if self.app.redraw || self.app.refresh {
            self.dirty = true;
        }
        self.find_tip();
    }

    fn focus_on(&mut self, f: Focus, all: bool) {
        self.focus = f;
        if f != Focus::Canvas {
            self.on = None;
            self.rows_used = false;
        }
        self.slide = 0.0;
        self.field = Field::new(&self.text(), all);
        self.show_caret();
        self.dirty = true;
    }

    fn show_caret(&mut self) {
        self.blink = true;
        self.clocks.blink = (self.focus != Focus::Canvas).then(|| Instant::now() + BLINK);
        self.dirty = true;
    }

    /// Does what's due by now; gives when to look again.
    pub fn clock(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if self.clocks.save.is_some_and(|t| t <= now) {
            self.clocks.save = None;
            self.app.save_now();
            self.settle();
        }
        if let Some((n, t)) = self.clocks.toast
            && t <= now
        {
            if self.app.toast.as_ref().is_some_and(|t| t.n == n) {
                self.app.toast = None;
                self.dirty = true;
            }
            self.clocks.toast = None;
        }
        if self.clocks.blink.is_some_and(|t| t <= now) {
            self.blink = !self.blink;
            self.clocks.blink = (self.focus != Focus::Canvas).then(|| now + BLINK);
            self.dirty = true;
        }
        let tip = self.tip.as_ref().map(|t| t.2 + TIP_WAIT);
        if let Some(t) = tip
            && t <= now
            && now - t < Duration::from_millis(60)
        {
            self.dirty = true;
        }
        let next = [
            self.clocks.save,
            self.clocks.toast.map(|t| t.1),
            self.clocks.blink,
            tip.filter(|t| *t > now),
        ];
        next.into_iter().flatten().min()
    }

    // ---------- The pointer ----------

    /// What's at a place in the window.
    fn zone_at(&self, (x, y): Pt) -> Option<usize> {
        self.zones.iter().rposition(|z| z.r.contains(x, y))
    }

    /// What's pointed at now.
    fn aim(&mut self) {
        let hot = self.at.and_then(|at| self.zone_at(at));
        let rect = |n: Option<usize>| n.and_then(|n| self.zones.get(n)).map(|z| z.r);
        if rect(hot) != rect(self.hot) || hot.is_some() != self.hot.is_some() {
            self.dirty = true;
        }
        self.hot = hot;
        self.find_tip();
    }

    fn find_tip(&mut self) {
        let free = matches!(self.held, Held::Nothing) && self.menu.is_none();
        let zone = self.hot.and_then(|n| self.zones.get(n));
        let found = match (zone, self.at) {
            _ if !free => None,
            (Some(z), _) => (!z.tip.is_empty()).then(|| (z.tip.clone(), z.r)),
            // What the app says about the canvas is shown by the pointer.
            (None, Some(at)) if self.app.dialog.is_none() => self.app.tip().map(|s| {
                let same = self.tip.as_ref().filter(|t| t.0 == s).map(|t| t.1);
                (s, same.unwrap_or(Rect::new(at.0, at.1, 0.0, 14.0)))
            }),
            _ => None,
        };
        let same = match (&found, &self.tip) {
            (Some(a), Some(b)) => a.0 == b.0 && (a.1 == b.1),
            (None, None) => true,
            _ => false,
        };
        if !same {
            if self.tip_shown().is_some() {
                self.dirty = true;
            }
            self.tip = found.map(|(s, r)| (s, r, Instant::now()));
        }
    }

    fn on_canvas(&self, at: Pt) -> Pt {
        let r = self.canvas();
        (at.0 - r.x, at.1 - r.y)
    }

    pub fn pointer(&self) -> Option<Pt> {
        self.at
    }

    pub fn moved(&mut self, at: Pt) {
        self.at = Some(at);
        let before = self.hot;
        self.aim();
        match self.held {
            Held::Canvas => {
                let p = self.on_canvas(at);
                self.app.motion(p);
            }
            Held::Text => {
                let n = self.letter_at(at);
                self.field.put(n, true);
                self.show_caret();
            }
            Held::Zone(..) => {}
            Held::Nothing => {
                if let (Some(m), Some(n)) = (&mut self.menu, self.hot) {
                    if let Act::Item(path) = &self.zones[n].act
                        && (m.path.len() < path.len() || m.path[..path.len()] != path[..])
                    {
                        m.path.clone_from(path);
                        // Menus in it open by themselves.
                        m.opened = path.len();
                        self.dirty = true;
                    }
                } else if self.hot.is_none() && self.app.dialog.is_none() {
                    let p = self.on_canvas(at);
                    self.app.motion(p);
                } else if before.is_none() {
                    self.app.leave();
                }
            }
        }
        self.settle();
    }

    pub fn left(&mut self) {
        self.at = None;
        self.aim();
        self.app.leave();
        self.settle();
    }

    /// How many times in a row it's been pressed here.
    fn clicked(&mut self, at: Pt) -> u32 {
        let (last, p, n) = self.clicks;
        let again = last.is_some_and(|t| t.elapsed() < Duration::from_millis(500))
            && (p.0 - at.0).abs() + (p.1 - at.1).abs() < 6.0;
        let n = if again { n + 1 } else { 1 };
        self.clicks = (Some(Instant::now()), at, n);
        n
    }

    pub fn pressed(&mut self, at: Pt, b: Button, m: Mods) {
        if !matches!(self.held, Held::Nothing) {
            return;
        }
        self.at = Some(at);
        self.aim();
        self.on = None;
        self.ring = false;
        let zone = self.hot.and_then(|n| self.zones.get(n)).cloned();
        if self.menu.is_some() {
            match zone {
                Some(z) if matches!(z.act, Act::Item(_)) => self.held = Held::Zone(z.r, z.act),
                _ => {
                    self.menu = None;
                    self.dirty = true;
                }
            }
            return;
        }
        match zone {
            Some(z) if b == Button::Left => match z.act {
                Act::Field => {
                    let n = self.letter_at(at);
                    match self.clicked(at) {
                        1 => {
                            self.field.put(n, m.shift);
                            self.held = Held::Text;
                        }
                        2 => self.field.select_word(n),
                        _ => self.field.select_all(),
                    }
                    self.show_caret();
                }
                Act::Frame(Frame::Move) => {
                    if self.app.panel.take().is_some() {
                        self.dirty = true;
                    }
                    let twice = self.clicked(at) == 2;
                    self.frames
                        .push(if twice { Frame::Maximize } else { Frame::Move });
                }
                act => {
                    self.held = Held::Zone(z.r, act);
                    self.dirty = true;
                }
            },
            // The right button opens the same menu as a roadmap's "More".
            Some(z) if b == Button::Right => {
                if let Act::Map(id) = z.act {
                    self.open_menu(Menu::Map(id), Rect::new(at.0, at.1, 0.0, 0.0));
                }
            }
            Some(_) => {}
            None => {
                self.held = Held::Canvas;
                let p = self.on_canvas(at);
                self.app.press(p, b, m);
            }
        }
        self.settle();
    }

    pub fn released(&mut self, at: Pt, b: Button) {
        self.at = Some(at);
        match std::mem::replace(&mut self.held, Held::Nothing) {
            Held::Canvas => {
                let p = self.on_canvas(at);
                self.app.release(p);
                if b == Button::Right && !self.app.menu.is_empty() {
                    self.open_menu(Menu::Context, Rect::new(at.0, at.1, 0.0, 0.0));
                }
                self.aim();
            }
            Held::Zone(r, act) => {
                self.dirty = true;
                self.aim();
                let now = self.hot.and_then(|n| self.zones.get(n)).map(|z| z.r);
                if now == Some(r) && b == Button::Left {
                    self.act(act, r);
                }
            }
            Held::Text | Held::Nothing => self.aim(),
        }
        self.settle();
    }

    /// The wheel turned, or fingers moved on a touchpad (see `App::wheel`).
    pub fn wheel(&mut self, delta: i32, sideways: bool, m: Mods) {
        let Some(at) = self.at else { return };
        if self.menu.is_some() {
            return;
        }
        if self.list.drawn && self.list.r.contains(at.0, at.1) {
            if !sideways {
                // A notch is three lines or so.
                let by = self.list.by - delta as f64 * 0.6;
                self.list.by = by.clamp(0.0, self.list.most);
                self.dirty = true;
            }
            return;
        }
        if self.hot.is_none() && self.app.dialog.is_none() {
            let p = self.on_canvas(at);
            self.app.wheel(delta, sideways, m, p);
        }
        self.settle();
    }

    pub fn cursor(&self) -> Shape {
        if let Held::Text = self.held {
            return Shape::Text;
        }
        if !matches!(self.held, Held::Canvas)
            && let Some(z) = self.hot.and_then(|n| self.zones.get(n))
        {
            return match z.act {
                Act::Field => Shape::Text,
                _ => Shape::Arrow,
            };
        }
        match self.app.cursor {
            Cursor::Arrow => Shape::Arrow,
            Cursor::Hand => Shape::Hand,
            Cursor::Move => Shape::Move,
            Cursor::Cross => Shape::Cross,
            Cursor::No => Shape::No,
            Cursor::Resize(h) => Shape::Resize(h),
        }
    }

    // ---------- Doing things ----------

    pub fn open_menu(&mut self, which: Menu, at: Rect) {
        let rows = match &which {
            Menu::Main => self.app.main_menu(),
            Menu::Card => self.app.card_menu(),
            Menu::View => self.app.view_menu(),
            Menu::Map(id) => map_menu(id).into(),
            Menu::Context => self.app.menu.clone(),
        };
        if !rows.is_empty() {
            self.menu = Some(Open {
                rows,
                path: vec![],
                opened: 0,
                at,
            });
            self.dirty = true;
        }
    }

    pub fn act(&mut self, act: Act, at: Rect) {
        self.app.refresh = true;
        match act {
            Act::Nothing | Act::Field => {}
            Act::Do(c) => self.app.run(c),
            Act::Bar(what) => {
                self.app.more = if self.app.more == what {
                    BarMore::Nothing
                } else {
                    what
                }
            }
            Act::Menu(which) => self.open_menu(which, at),
            Act::Map(id) => {
                self.app.open_roadmap(&id);
                self.app.panel = None;
            }
            Act::Spot(n) => self.app.spot_run(n),
            Act::Undo => {
                self.app.toast = None;
                self.app.run(Cmd::Undo);
            }
            Act::Answer(yes) => self.app.dialog_closed(yes),
            Act::Item(path) => self.pick_row(&path),
            Act::Frame(f) => self.frames.push(f),
        }
    }

    /// Does a row of the open menu, or opens the menu in it.
    fn pick_row(&mut self, path: &[usize]) {
        let Some(m) = &mut self.menu else { return };
        let Some((last, above)) = path.split_last() else {
            return;
        };
        m.path = above.to_vec();
        let row = m.rows(above.len()).get(*last).cloned();
        m.path.push(*last);
        match row {
            Some(Row::Do(_, c)) => {
                self.menu = None;
                self.app.run(c);
            }
            Some(Row::Sub(..)) => m.opened = path.len(),
            _ => {}
        }
        self.dirty = true;
    }

    // ---------- Typing ----------

    /// The text in the box that has the keyboard.
    fn text(&self) -> String {
        let e = self.app.editor.as_ref();
        let s = match self.focus {
            Focus::Title => e.map(|e| &e.title),
            Focus::Body => e.map(|e| &e.body),
            Focus::Spot => self.app.spot.as_ref().map(|s| &s.text),
            Focus::Name => match &self.app.dialog {
                Some(Dialog::Name { text, .. }) => Some(text),
                _ => None,
            },
            Focus::Canvas => None,
        };
        s.cloned().unwrap_or_default()
    }

    /// Tells the app what's in the box now.
    fn typed(&mut self) {
        let s = self.field.text.clone();
        match self.focus {
            Focus::Title => self.app.typed(false, &s),
            Focus::Body => self.app.typed(true, &s),
            Focus::Spot => {
                self.rows_used = false;
                self.app.spot_typed(&s)
            }
            Focus::Name => self.app.dialog_typed(&s),
            Focus::Canvas => {}
        }
    }

    /// The place in the text nearest to one in the window.
    fn letter_at(&self, at: Pt) -> usize {
        let Some(g) = &self.geo else { return 0 };
        let (x, y) = ((at.0 - g.at.0) / g.zoom, (at.1 - g.at.1) / g.zoom);
        let n = g.l.nearest(&self.shown, x, y);
        n.min(self.field.text.len())
    }

    fn insert(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        let s: String = if self.focus == Focus::Body {
            s
        } else {
            s.replace('\n', " ")
        };
        let s: String = s
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        if !s.is_empty() {
            self.field.insert(&s);
            self.typed();
            self.show_caret();
        }
    }

    /// Types `s` in the text box.
    pub fn put_in(&mut self, s: &str) {
        self.insert(s);
    }

    /// What an input method is putting together.
    pub fn composing(&mut self, s: &str) {
        if self.focus != Focus::Canvas && self.field.composing != s {
            if self.field.composing.is_empty() && self.field.caret != self.field.anchor {
                self.field.delete(Go::Back);
                self.typed();
            }
            self.field.composing = s.to_string();
            self.show_caret();
        }
    }

    /// What an input method put together.
    pub fn composed(&mut self, s: &str) {
        self.field.composing.clear();
        if self.focus != Focus::Canvas {
            self.insert(s);
            self.settle();
        }
    }

    pub fn key(&mut self, k: &Key) {
        self.tip = None;
        let panel = self.app.panel;
        if self.menu.is_some() {
            self.menu_key(k.code);
        } else {
            let typing = self.focus != Focus::Canvas;
            let cmd = self.app.dialog.is_none().then(|| {
                let m = k.mods;
                shortcut(k.code, m.ctrl, m.shift, k.alt, typing)
            });
            if let Some(Some(c)) = cmd {
                self.app.run(c);
            } else if !self.control_key(k) && !self.box_key(k) {
                if typing {
                    self.type_key(k);
                } else if self.app.dialog.is_none() && !k.alt {
                    self.app.key(k.code, k.mods);
                }
            }
        }
        if self.app.panel.is_some() && self.app.panel != panel {
            self.enter = self.app.panel;
        }
        self.app.refresh = true;
        self.settle();
    }

    fn menu_key(&mut self, code: u32) {
        let Some(m) = &mut self.menu else { return };
        // The menu the keys are in: the last one open that has a row picked.
        let level = m.path.len().saturating_sub(1);
        let rows = m.rows(level);
        let now = m.path.get(level).copied();
        let n = rows.len();
        let step = |from: usize, by: usize| {
            let mut i = from;
            for _ in 0..n {
                i = (i + by) % n;
                if rows[i] != Row::Line {
                    break;
                }
            }
            i
        };
        let to = match code {
            0x28 => step(now.unwrap_or(n - 1), 1),
            0x26 => step(now.unwrap_or(0), n - 1),
            0x1B => {
                self.menu = None;
                return;
            }
            0x25 => {
                m.path.truncate(level.max(1));
                m.opened = 0;
                return;
            }
            0x27 | 0x0D | 0x20 => {
                let Some(i) = now else { return };
                if matches!(rows[i], Row::Sub(..)) {
                    m.opened = level + 1;
                    m.path.push(0);
                } else if code != 0x27 {
                    let path = m.path.clone();
                    self.pick_row(&path);
                }
                return;
            }
            _ => return,
        };
        m.path.truncate(level);
        m.path.push(to);
        m.opened = level;
    }

    /// Keys that mean something to what the text box is in, and not to its text.
    fn box_key(&mut self, k: &Key) -> bool {
        let (enter, escape) = (k.code == 0x0D, k.code == 0x1B);
        let a = &mut self.app;
        if let Some(d) = &a.dialog {
            // Deleting is only done by its button.
            let yes = matches!(d, Dialog::Name { .. });
            if enter || escape {
                a.dialog_closed(enter && yes);
            }
            return enter || escape;
        }
        match self.focus {
            Focus::Spot => match k.code {
                0x28 | 0x26 | 0x09 => {
                    let back = k.code == 0x26 || (k.code == 0x09 && k.mods.shift);
                    a.spot_move(if back { -1 } else { 1 });
                    self.rows_used = true;
                }
                _ if escape => a.close_spot(),
                _ if enter => {
                    if let Some(n) = a.spot.as_ref().map(|s| s.on) {
                        a.spot_run(n);
                    }
                }
                _ => return false,
            },
            Focus::Title | Focus::Body => {
                let body = self.focus == Focus::Body;
                match k.code {
                    _ if escape || (enter && k.mods.ctrl) => a.close_editor(),
                    _ if enter && !body => a.title_entered(),
                    0x09 if body => a.asks.push(Ask::FocusTitle { all: false }),
                    0x09 => {
                        let text = a.editor.as_ref().map(|e| e.kind);
                        if text == Some(CardKind::Description) {
                            a.asks.push(Ask::FocusBody);
                        }
                    }
                    _ => return false,
                }
            }
            _ => return false,
        }
        self.follow = self.focus == Focus::Spot;
        true
    }

    /// Keys for the text box itself.
    fn type_key(&mut self, k: &Key) {
        let (ctrl, shift) = (k.mods.ctrl, k.mods.shift);
        let mac = mac_like();
        // On a Mac it's ⌥ that goes by words; ⌘ goes to the line's ends.
        let word = if mac { k.alt } else { ctrl };
        let line = mac && ctrl;
        let rtl = crate::text::rtl(&self.field.text);
        let forward = |on: bool| match (on, word) {
            (true, false) => Go::Forward,
            (true, true) => Go::WordForward,
            (false, false) => Go::Back,
            (false, true) => Go::WordBack,
        };
        match k.code {
            0x25 | 0x27 if line => self.line_end(k.code == 0x27, shift),
            0x25 | 0x27 => self.field.go(forward((k.code == 0x27) != rtl), shift),
            0x26 | 0x28 if line => {
                let go = if k.code == 0x26 { Go::Start } else { Go::End };
                self.field.go(go, shift);
            }
            0x26 | 0x28 => self.by_line(k.code == 0x28, shift),
            0x24 | 0x23 if word => {
                let go = if k.code == 0x24 { Go::Start } else { Go::End };
                self.field.go(go, shift);
            }
            0x24 | 0x23 => self.line_end(k.code == 0x23, shift),
            0x08 | 0x2E => {
                self.field.delete(forward(k.code == 0x2E));
                self.typed();
            }
            0x0D => self.insert("\n"),
            _ if ctrl && !k.alt => match char::from_u32(k.code) {
                Some('A') => self.field.select_all(),
                Some(c @ ('C' | 'X')) => {
                    let s = self.field.selected_text().to_string();
                    if !s.is_empty() && clip::set_text(&s).is_ok() && c == 'X' {
                        self.field.delete(Go::Back);
                        self.typed();
                    }
                }
                Some('V') => {
                    if let clip::Clip::Text(s) = clip::get() {
                        self.insert(&s);
                    }
                }
                Some(c @ ('Z' | 'Y')) => {
                    self.field.step_back(c == 'Y' || shift);
                    self.typed();
                }
                _ => return,
            },
            _ => match &k.text {
                Some(s) => {
                    let s = s.clone();
                    self.insert(&s);
                }
                None => return,
            },
        }
        self.show_caret();
    }

    /// Up or down a line.
    fn by_line(&mut self, down: bool, select: bool) {
        let Some(g) = &self.geo else { return };
        let c = g.caret;
        let y = if down {
            c.bottom() + c.h * 0.5
        } else {
            c.y - c.h * 0.5
        };
        let bottom = g.at.1 + g.l.size().1 * g.zoom;
        let n = if y < g.at.1 {
            0
        } else if y > bottom {
            self.field.text.len()
        } else {
            self.letter_at((c.x + c.w / 2.0, y))
        };
        self.field.put(n, select);
    }

    /// To the start or the end of the line.
    fn line_end(&mut self, end: bool, select: bool) {
        let Some(g) = &self.geo else { return };
        let starts: Vec<usize> = g.l.lines().iter().map(|l| l.0).collect();
        let s = &self.field.text;
        let i = self.field.caret;
        let n = starts.iter().rposition(|x| *x <= i).unwrap_or(0);
        let to = if end {
            match starts.get(n + 1) {
                // Before the space or line break it ends with.
                Some(next) => s[..*next].trim_end_matches([' ', '\n']).len().max(i),
                None => s.len(),
            }
        } else {
            starts.get(n).copied().unwrap_or(0)
        };
        self.field.put(to, select);
    }

    /// Files dropped on the window.
    pub fn drop_files(&mut self, files: &[PathBuf]) {
        let (w, h) = self.app.view_size();
        let p = self.at.map_or((w / 2.0, h / 2.0), |at| self.on_canvas(at));
        let at = self.app.cam.world(p.0, p.1);
        self.app.add_images(files, at, None);
        self.app.refresh = true;
        self.settle();
    }

    /// The window is closing: everything's saved.
    pub fn finish(&mut self) {
        self.app.save_now();
        self.app.store.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Panel;
    use crate::skia::gfx::draw_to_pixels;
    use crate::store::Store;
    use crate::theme::Theme;

    struct Test {
        ui: Ui,
        dir: PathBuf,
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Test {
        /// A window on a folder of its own.
        fn new(name: &str) -> Test {
            let dir =
                std::env::temp_dir().join(format!("roadmap-ui-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let ui = Ui::new(App::open(Store::open_in(dir.clone())));
            let mut t = Test { ui, dir };
            t.draw();
            t
        }

        fn draw(&mut self) {
            self.ui.settle();
            draw_to_pixels(1200, 800, |g| self.ui.paint(g.c, 1200.0, 800.0)).unwrap();
        }

        /// Clicks on what does `act`.
        fn click(&mut self, act: &Act) {
            let z = self.ui.zones.iter().rev().find(|z| z.act == *act);
            let r = z.unwrap_or_else(|| panic!("nothing does {act:?}")).r;
            self.click_at((r.x + r.w / 2.0, r.mid_y()));
        }

        fn click_at(&mut self, at: Pt) {
            self.ui.moved(at);
            self.ui.pressed(at, Button::Left, Mods::default());
            self.draw();
            self.ui.released(at, Button::Left);
            self.draw();
        }

        fn key(&mut self, code: u32, ctrl: bool, text: &str) {
            self.ui.key(&Key {
                code,
                mods: Mods { ctrl, shift: false },
                alt: false,
                text: (!text.is_empty()).then(|| text.to_string()),
            });
            self.draw();
        }
    }

    #[test]
    fn cards_are_added_and_typed_in() {
        let mut t = Test::new("add");
        t.click(&Act::Do(Cmd::AddCard));
        assert_eq!(t.ui.focus, Focus::Spot);
        t.key(0x50, false, "P");
        t.key(0x4C, false, "l");
        assert_eq!(t.ui.app.spot.as_ref().unwrap().text, "Pl");
        // Down to "Description card", and add it: its text is next.
        t.key(0x28, false, "");
        t.key(0x0D, false, "\r");
        assert_eq!(t.ui.focus, Focus::Body);
        t.key(0x41, false, "a");
        t.key(0x0D, false, "\r");
        t.key(0x42, false, "b");
        // V is for choosing a tool, but not while typing.
        t.key(0x56, false, "v");
        t.key(0x5A, true, "");
        t.key(0x1B, false, "");
        let d = &t.ui.app.doc;
        assert_eq!(
            (d.items[0].title.as_str(), d.items[0].notes.as_str()),
            ("Pl", "a\n")
        );
        assert_eq!(t.ui.focus, Focus::Canvas);
        t.click(&Act::Do(Cmd::Undo));
        t.ui.finish();
    }

    #[test]
    fn roadmaps_are_named_in_a_dialog() {
        let mut t = Test::new("name");
        t.click(&Act::Menu(Menu::Main));
        t.click(&Act::Item(vec![1]));
        assert_eq!(t.ui.focus, Focus::Name);
        // All of it is selected, so typing replaces it.
        t.ui.composed("تجربة");
        t.draw();
        // What's behind the dialog can't be pressed, and the app's shortcuts wait.
        t.key(0x4E, true, "");
        assert!(t.ui.app.spot.is_none());
        t.click(&Act::Answer(true));
        assert_eq!(t.ui.app.doc.name, "تجربة");
        assert_eq!(t.ui.focus, Focus::Canvas);
    }

    #[test]
    fn menus_work_with_the_keys_too() {
        let mut t = Test::new("menu");
        t.click(&Act::Menu(Menu::Main));
        // Up from nothing is "About"; Theme is four rows and a line above it.
        for _ in 0..4 {
            t.key(0x26, false, "");
        }
        t.key(0x27, false, "");
        t.key(0x28, false, "");
        t.key(0x0D, false, "\r");
        assert!(t.ui.menu.is_none());
        assert_eq!(t.ui.app.pal.theme, Theme::Nodes);
        // A press outside only closes the menu.
        t.click(&Act::Menu(Menu::View));
        t.click_at((600.0, 300.0));
        assert!(t.ui.menu.is_none() && t.ui.app.spot.is_none());
        // Held on a button and let go elsewhere: nothing happens.
        let z =
            t.ui.zones
                .iter()
                .find(|z| z.act == Act::Do(Cmd::Show(Panel::Themes)));
        let r = z.unwrap().r;
        t.ui.pressed((r.x + 5.0, r.y + 5.0), Button::Left, Mods::default());
        t.ui.moved((600.0, 300.0));
        t.ui.released((600.0, 300.0), Button::Left);
        assert!(t.ui.app.panel.is_none());
        Theme::Studio.apply();
    }

    #[test]
    fn everything_is_reached_with_the_keys() {
        for theme in Theme::ALL {
            let mut t = Test::new(&format!("tab-{}", theme.name().replace(' ', "")));
            t.ui.app.run(Cmd::SetTheme(theme));
            t.draw();
            // All the way round, and back to the canvas.
            let mut been = vec![];
            loop {
                t.key(0x09, false, "");
                let Some(on) = t.ui.on.clone() else { break };
                assert!(!been.contains(&on), "{on:?} twice");
                been.push(on);
                assert!(been.len() < 60);
            }
            for act in [
                Act::Do(Cmd::AddCard),
                Act::Menu(Menu::Main),
                Act::Menu(Menu::View),
                Act::Do(Cmd::ZoomIn),
            ] {
                assert!(been.iter().any(|b| b.0 == act), "{act:?} in {theme:?}");
            }
            // The list of themes is gone into, and along with the arrows.
            t.ui.key(&Key {
                code: 0x4B,
                mods: Mods {
                    ctrl: true,
                    shift: true,
                },
                ..Default::default()
            });
            t.draw();
            assert_eq!(t.ui.on, Some((Act::Do(Cmd::SetTheme(theme)), 0)));
            let n = Theme::ALL.iter().position(|o| *o == theme).unwrap();
            t.key(if n == 3 { 0x25 } else { 0x27 }, false, "");
            t.key(0x0D, false, "\r");
            let now = Theme::ALL[if n == 3 { 2 } else { n + 1 }];
            assert_eq!(t.ui.app.pal.theme, now);
        }
        Theme::Studio.apply();
    }

    #[test]
    fn dialogs_keep_the_keys() {
        let mut t = Test::new("modal");
        let id = t.ui.app.doc.id.clone();
        t.ui.app.run(Cmd::RenameRoadmap(id.clone()));
        t.draw();
        // The box, Save, Cancel, and round again.
        assert!(t.ui.on.is_none());
        t.key(0x09, false, "");
        assert_eq!(t.ui.on, Some((Act::Answer(true), 0)));
        t.key(0x58, false, "x");
        t.key(0x09, false, "");
        assert_eq!(t.ui.on, Some((Act::Answer(false), 0)));
        t.key(0x09, false, "");
        assert!(t.ui.on.is_none());
        t.key(0x58, false, "y");
        assert_eq!(t.ui.field.text, "y");
        t.key(0x0D, false, "\r");
        assert_eq!(t.ui.app.doc.name, "y");
        // Deleting isn't what Enter does by itself.
        t.ui.app.run(Cmd::DeleteRoadmap(id.clone()));
        t.draw();
        assert_eq!(t.ui.on, Some((Act::Answer(false), 0)));
        t.key(0x0D, false, "\r");
        assert!(t.ui.app.dialog.is_none());
        assert_eq!(t.ui.app.doc.id, id);
    }

    #[test]
    fn alt_goes_from_card_to_card() {
        let mut t = Test::new("cards");
        for (name, x, y) in [("a", 0.0, 0.0), ("b", 400.0, 0.0), ("c", 0.0, 300.0)] {
            t.ui.app.doc.items.push(crate::model::Item {
                id: name.into(),
                title: name.into(),
                pos: Some([x, y]),
                ..Default::default()
            });
        }
        let mut go = |code, to: &str| {
            t.ui.key(&Key {
                code,
                alt: true,
                ..Default::default()
            });
            t.draw();
            assert_eq!(t.ui.app.selected_item().as_deref(), Some(to));
        };
        go(0x27, "a");
        go(0x27, "b");
        go(0x27, "b");
        go(0x25, "a");
        go(0x28, "c");
        go(0x26, "a");
    }

    #[test]
    fn screen_readers_are_told_everything() {
        use accesskit::{Action, ActionRequest, TreeId};
        use accesskit_consumer::Tree;
        let mut t = Test::new("access");
        // (Reading it checks that it hangs together.)
        let read = |t: &Test| Tree::new(t.ui.tree(2.0), true);
        let focus = |t: &Test| {
            let tree = read(t);
            let n = tree.state().focus().unwrap();
            (n.role(), n.label().unwrap_or_default())
        };
        let mut names = vec![];
        for (_, n) in t.ui.tree(1.0).nodes {
            if n.role() == accesskit::Role::Button {
                let name = n.label().unwrap_or_default().to_string();
                assert!(!name.is_empty() && !name.contains('('), "{n:?}");
                names.push(name);
            }
        }
        for n in ["Add a card", "Close", "Zoom, 90%", "More", "Theme"] {
            // (A Mac has its own button for closing.)
            let own = n == "Close" && mac_like();
            assert!(
                own || names.iter().any(|m| m == n),
                "{n} isn't in {names:?}"
            );
        }
        t.click(&Act::Do(Cmd::AddCard));
        t.ui.composed("Plan");
        t.draw();
        assert_eq!(focus(&t).0, accesskit::Role::TextInput);
        t.key(0x28, false, "");
        assert!(
            focus(&t).1.starts_with("Description card"),
            "{:?}",
            focus(&t)
        );
        t.key(0x0D, false, "\r");
        t.ui.composed("One\nTwo خطة\n");
        t.draw();
        {
            let tree = read(&t);
            let n = tree.state().focus().unwrap();
            assert_eq!(n.role(), accesskit::Role::MultilineTextInput);
            assert_eq!(n.document_range().text(), "One\nTwo خطة\n");
            assert!(n.text_selection().unwrap().is_degenerate());
        }
        t.key(0x1B, false, "");
        t.key(0x1B, false, "");
        assert_eq!(focus(&t).1, crate::app::shown_name(&t.ui.app.doc.name));
        // A card is picked, and its menu opened.
        let card =
            t.ui.tree(1.0).nodes.into_iter().find(|(_, n)| {
                n.role() == accesskit::Role::ListBoxOption && n.label() == Some("Plan")
            });
        let ask = |t: &mut Test, id, action| {
            t.ui.asked(&ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node: id,
                data: None,
            });
            t.draw();
        };
        let id = card.expect("the card").0;
        ask(&mut t, id, Action::Click);
        assert!(t.ui.app.selected_item().is_some());
        assert_eq!(focus(&t).1, "Plan");
        ask(&mut t, id, Action::ShowContextMenu);
        assert_eq!(focus(&t), (accesskit::Role::MenuItem, "Edit".into()));
        t.key(0x1B, false, "");
        t.ui.app.run(Cmd::Shortcuts);
        t.draw();
        assert_eq!(focus(&t), (accesskit::Role::Button, "Close".into()));
    }

    #[test]
    fn clicks_put_the_caret_between_letters() {
        let mut t = Test::new("caret");
        t.click(&Act::Do(Cmd::AddCard));
        t.ui.composed("Hello خطة");
        t.draw();
        for i in [0, 1, 5] {
            t.ui.field.put(i, false);
            t.draw();
            let c = t.ui.geo.as_ref().unwrap().caret;
            t.ui.field.put(2, false);
            t.click_at((c.x + 1.0, c.mid_y()));
            assert_eq!(t.ui.field.caret, i);
        }
        // Twice selects the word.
        let c = t.ui.geo.as_ref().unwrap().caret;
        t.click_at((c.x - 12.0, c.mid_y()));
        t.click_at((c.x - 12.0, c.mid_y()));
        assert_eq!(t.ui.field.selected_text(), "Hello");
    }
}
