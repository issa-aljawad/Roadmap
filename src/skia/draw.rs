//! What's around and over the canvas, drawn: the bars, tools, lists, menus and dialogs,
//! laid out the way the theme in use has them. (`winui::ui` is the same for Windows, where
//! they're its own controls.)

use super::layout::Layout;
use super::pen::{Act, Frame, Look, Menu, Pen, words};
use super::ui::{Caps, Focus, Geo, MORE_KEYS, Open, Ui, keys_shown, mac_like};
use crate::app::{
    ALIGNS, App, Bar, BarMore, Cmd, Dialog, Editor, Panel, Row, Spot, Toast, Tool, shown_name,
};
use crate::gfx::{Pt, Rect, Rgb, mix};
use crate::look::*;
use crate::model::{COLORS, CardKind, Item, Roadmap};
use crate::progress;
use crate::space;
use crate::text::{How, Rich, Style, label};
use crate::theme::{Palette, Shape, Theme, face};
use std::rc::Rc;

/// The height of Node studio's bar under the canvas.
const BOTTOM: f64 = 56.0;
/// The buttons that close, grow and hide the window.
const CAPTION: f64 = 46.0;

/// Room the window's own buttons take at the top left and right.
fn caption(c: &Caps) -> (f64, f64) {
    match (mac_like(), c.fullscreen) {
        (true, true) => (0.0, 0.0),
        (true, false) => (72.0, 0.0),
        _ => (0.0, 3.0 * CAPTION),
    }
}

/// Where the canvas is in a window `w` by `h`.
pub fn canvas_rect(t: Theme, w: f64, h: f64) -> Rect {
    let top = match t {
        Theme::Nodes | Theme::Bold => bar_h(t),
        _ => 0.0,
    };
    let under = if t == Theme::Nodes { BOTTOM } else { 0.0 };
    Rect::new(0.0, top, w, (h - top - under).max(0.0))
}

/// Where the lists that open from the top start.
fn under_bar(t: Theme) -> f64 {
    let docked = matches!(t, Theme::Nodes | Theme::Bold);
    t.insets()[1] + 4.0 + if docked { 4.0 } else { 0.0 }
}

impl Ui {
    // ---------- The strip at the top ----------

    pub fn title_bar(&self, d: &Pen, wide: f64) {
        let (a, p) = (&self.app, &d.p);
        let t = p.theme;
        let h = bar_h(t);
        let mid = h / 2.0;
        let (before, after) = caption(&self.caps);
        let end = wide - after;
        let plan = progress::plan(&a.doc);
        if matches!(t, Theme::Nodes | Theme::Bold) {
            d.g.fill_rect(&Rect::new(0.0, 0.0, wide, h), p.panel, 1.0);
        }
        if t == Theme::Bold {
            d.g.fill_rect(&Rect::new(0.0, h - 3.0, wide, 3.0), p.fg, 1.0);
        }
        d.zone(&Rect::new(0.0, 0.0, wide, h), Act::Frame(Frame::Move), "");
        let y = mid - BTN / 2.0;
        // The buttons at the right, `x` being where they end; gives where they start.
        let themes_and_more = |x: f64| {
            let x = x - 2.0 * BTN - 2.0;
            let c = Cmd::Show(Panel::Themes);
            let on = a.panel == Some(Panel::Themes);
            d.small(
                x,
                y,
                "\u{E790}",
                16.0,
                on,
                Act::Do(c),
                "Theme (Ctrl+Shift+K)",
            );
            let more = Act::Menu(Menu::Main);
            d.small(x + BTN + 2.0, y, "\u{E712}", 16.0, false, more, "More");
            x
        };
        let summary = plan.summary();
        let summary_w = label(&summary, 13.0, false, None).w;
        // The roadmap's name: it opens the list of them.
        let name = |x: f64, size: f64, max: f64| {
            let l = label(shown_name(&a.doc.name), size, true, Some(max));
            let r = Rect::new(x, y, l.w + 39.0, BTN);
            d.button(
                &r,
                Look::Flat,
                Act::Do(Cmd::Show(Panel::Maps)),
                "Roadmaps (F9)",
            );
            d.named(&format!("{}, roadmaps", shown_name(&a.doc.name)));
            l.paint(d.g, (x + 10.0, mid - l.h / 2.0), p.fg, 1.0);
            d.icon("\u{E70D}", (x + l.w + 24.0, mid + 1.0), 12.0, p.quiet, 1.0);
        };
        match t {
            Theme::Studio => {
                let x = if before > 0.0 { before + 8.0 } else { 16.0 };
                let edge = 4.0 + p.edge_w;
                let max = 320.0f64.min((wide - 500.0).max(120.0));
                let w = label(shown_name(&a.doc.name), 14.0, true, Some(max)).w + 39.0;
                d.panel(&Rect::new(x, mid - 23.0, w + 2.0 * edge, 46.0));
                name(x + edge, 14.0, max);

                let with = wide > 760.0;
                let mut w = 2.0 * BTN + 2.0 + 2.0 * edge;
                if with {
                    w += 54.0 + 2.0 + summary_w + 12.0 + 2.0;
                }
                let r = Rect::new(end - 12.0 - w, mid - 23.0, w, 46.0);
                d.panel(&r);
                if with {
                    bar_of(d, r.x + edge + 8.0, mid, plan.fraction());
                    let x = r.x + edge + 62.0;
                    d.text(&summary, 13.0, false, p.quiet, x, mid, None);
                }
                themes_and_more(r.right() - edge);
            }
            Theme::Sketch => {
                name(if before > 0.0 { before + 6.0 } else { 14.0 }, 18.0, 190.0);
                themes_and_more(end - 8.0);
                if wide >= SKETCH_WIDE {
                    let x = ((wide - SKETCH_W) / 2.0).round();
                    self.sketch_tools(d, x, mid - 25.0);
                }
            }
            _ => {
                let bold = t == Theme::Bold;
                let mut x = before;
                // What's left for the tabs, beside everything else.
                let mut room = wide - before - after - 4.0 * BTN - 30.0;
                if wide > 760.0 {
                    let size = if bold { 18.0 } else { 14.0 };
                    x += 14.0;
                    x += d.text("Roadmap", size, true, p.fg, x, mid, None) + 14.0;
                    room -= if bold { 120.0 } else { 90.0 };
                }
                let right = themes_and_more(end - 8.0);
                if wide > 900.0 {
                    let x = right - 8.0 - summary_w;
                    d.text(&summary, 13.0, false, p.quiet, x, mid, None);
                    room -= summary_w + 16.0;
                }
                x = self.tabs(d, x, room);
                let new = Act::Do(Cmd::NewRoadmap);
                d.small(
                    x,
                    y,
                    "\u{E710}",
                    16.0,
                    false,
                    new,
                    "New roadmap (Ctrl+Shift+N)",
                );
                let all = Act::Do(Cmd::Show(Panel::Maps));
                let on = a.panel == Some(Panel::Maps);
                d.small(
                    x + BTN + 2.0,
                    y,
                    "\u{E70D}",
                    16.0,
                    on,
                    all,
                    "All roadmaps (F9)",
                );
            }
        }
        if after > 0.0 {
            self.window_buttons(d, end, h);
        }
    }

    /// The buttons that hide, grow and close the window.
    fn window_buttons(&self, d: &Pen, x: f64, h: f64) {
        let p = &d.p;
        let h = if p.theme == Theme::Bold { h - 3.0 } else { h };
        let (grow, called) = if self.caps.maximized {
            ("\u{E923}", "Restore")
        } else {
            ("\u{E922}", "Maximize")
        };
        let all = [
            ("\u{E738}", Frame::Minimize, 14.0, "Minimize"),
            (grow, Frame::Maximize, 12.0, called),
            ("\u{E8BB}", Frame::Close, 15.0, "Close"),
        ];
        for (n, (name, f, size, called)) in all.into_iter().enumerate() {
            let r = Rect::new(x + n as f64 * CAPTION, 0.0, CAPTION, h);
            let mut ink = p.fg;
            if d.hot == Some(r) {
                let (c, a) = if f == Frame::Close {
                    ink = (1.0, 1.0, 1.0);
                    ((0.77, 0.17, 0.11), if d.held { 0.85 } else { 1.0 })
                } else if p.theme == Theme::Bold {
                    (p.canvas, 1.0)
                } else {
                    (p.fg, if d.held { 0.12 } else { 0.07 })
                };
                d.g.fill_rect(&r, c, a);
            }
            d.icon(name, (r.x + CAPTION / 2.0, h / 2.0), size, ink, 1.0);
            d.zone(&r, Act::Frame(f), "");
            d.named(called);
        }
    }

    /// A tab for each roadmap, as many as there's room for; the open one always. Gives
    /// where they end.
    fn tabs(&self, d: &Pen, mut x: f64, room: f64) -> f64 {
        let (a, p) = (&self.app, &d.p);
        let bold = p.theme == Theme::Bold;
        let h = bar_h(p.theme);
        let maps = maps(a);
        let text = |r: &Roadmap| label(shown_name(&r.name), 14.0, true, Some(170.0)).w;
        let open = maps.iter().position(|r| r.id == a.doc.id).unwrap_or(0);
        let mut left = room - text(maps[open]) - 36.0;
        let mut shown = vec![open];
        for (n, r) in maps.iter().enumerate().filter(|(n, _)| *n != open) {
            left -= text(r) + 40.0;
            if left < 0.0 {
                break;
            }
            shown.push(n);
        }
        shown.sort_unstable();
        for n in shown {
            let (m, on) = (maps[n], n == open);
            let w = text(m) + if bold { 38.0 } else { 32.0 };
            let act = Act::Map(m.id.clone());
            let ink = if on || bold { p.fg } else { p.quiet };
            if bold {
                let r = Rect::new(x, ((h - 41.0) / 2.0).round(), w, 38.0);
                let (fill, edge) = if on {
                    (p.canvas, p.fg)
                } else {
                    (p.panel, p.panel)
                };
                d.boxed(&r, 0.0, fill, edge, 3.0);
                d.button(&r.grow(-3.0), Look::Flat, act, "");
            } else {
                let r = Rect::new(x, 0.0, w, h);
                if on {
                    d.g.fill_rect(&r, p.canvas, 1.0);
                    d.g.fill_rect(&Rect::new(x, 0.0, w, 2.0), p.accent, 1.0);
                    d.zone(&r, act, "");
                } else {
                    let r = Rect::new(x, 6.0, w, h - 12.0);
                    d.button(&r, Look::Flat, act, "");
                }
            }
            let mid = if bold { (h - 3.0) / 2.0 } else { h / 2.0 };
            let strong = on || bold;
            let name = shown_name(&m.name);
            d.named(name);
            d.is_on(on);
            let tw = label(name, 14.0, strong, Some(170.0)).w;
            d.text(
                name,
                14.0,
                strong,
                ink,
                x + (w - tw) / 2.0,
                mid,
                Some(170.0),
            );
            x += w + 2.0;
        }
        x
    }

    // ---------- What opens from the top ----------

    /// The list of roadmaps.
    fn maps_view(&mut self, d: &Pen) -> Rect {
        let p = &d.p;
        let row_h = if p.theme == Theme::Sketch { 66.0 } else { 58.0 };
        let all: Vec<_> = maps(&self.app)
            .iter()
            .map(|r| {
                (
                    r.id.clone(),
                    shown_name(&r.name).to_string(),
                    progress::plan(r),
                )
            })
            .collect();
        let y = under_bar(p.theme);
        let most = self.app.view_size().1 - y - 12.0;
        let pad = 8.0 + p.edge_w;
        let h = all.len() as f64 * row_h + BTN + 24.0 + 2.0 * p.edge_w;
        let at = Rect::new(16.0, y, MAPS_W, h.min(most).max(120.0));
        d.panel(&at);
        let (x, w) = (at.x + pad, at.w - 2.0 * pad);
        d.text(
            "Roadmaps",
            15.0,
            true,
            p.fg,
            x + 12.0,
            at.y + pad + BTN / 2.0,
            None,
        );
        let new = Act::Do(Cmd::NewRoadmap);
        d.small(
            x + w - BTN - 4.0,
            at.y + pad,
            "\u{E710}",
            14.0,
            false,
            new,
            "New roadmap (Ctrl+Shift+N)",
        );
        let top = at.y + pad + BTN + 4.0;
        let list = Rect::new(x, top, w, at.bottom() - pad - top);
        let open = self.app.doc.id.clone();
        self.list(d, "maps", &list, all.len() as f64 * row_h, |d| {
            for (n, (id, name, plan)) in all.iter().enumerate() {
                let r = Rect::new(0.0, n as f64 * row_h + 2.0, w, row_h - 4.0);
                let look = if *id == open {
                    Look::Filled(mix(p.fg, p.panel, 0.09))
                } else {
                    Look::Flat
                };
                d.button(&r, look, Act::Map(id.clone()), "");
                d.named(&format!("{name}, {}", plan.summary()));
                d.is_on(*id == open);
                let line = label(name, 14.0, true, Some(w - BTN - 32.0));
                let small = label(&plan.summary(), 12.0, false, None);
                let y = r.mid_y() - (line.h + 3.0 + small.h) / 2.0;
                line.paint(d.g, (12.0, y), p.fg, 1.0);
                let mid = y + line.h + 3.0 + small.h / 2.0;
                let mut x = 12.0;
                if plan.steps > 0 {
                    bar_of(d, x, mid, plan.fraction());
                    x += 50.0;
                }
                small.paint(d.g, (x, mid - small.h / 2.0), p.quiet, 1.0);
                let more = Act::Menu(Menu::Map(id.clone()));
                let y = r.mid_y() - BTN / 2.0;
                d.small(w - BTN - 4.0, y, "\u{E712}", 14.0, false, more, "");
                d.named(&format!("More for {name}"));
            }
        });
        at
    }

    /// The themes to pick from, each with a small picture of it.
    fn themes_view(&self, d: &Pen) -> Rect {
        let p = &d.p;
        let head = if p.theme == Theme::Sketch { 34.0 } else { 28.0 };
        let w = 2.0 * TILE_W + 6.0 + 20.0 + 2.0 * p.edge_w;
        let h = 2.0 * TILE_H + 12.0 + head + 20.0 + 2.0 * p.edge_w;
        let vw = self.app.view_size().0;
        let x = (vw - w - 12.0 - caption(&self.caps).1 * 0.5).max(8.0);
        let at = Rect::new(x, under_bar(p.theme), w, h);
        d.panel(&at);
        let (x, y) = (at.x + 10.0 + p.edge_w, at.y + 10.0 + p.edge_w);
        let title = label("Theme", 15.0, true, None);
        title.paint(d.g, (x + 6.0, y), p.fg, 1.0);
        for (n, t) in Theme::ALL.into_iter().enumerate() {
            let on = t == p.theme;
            let r = Rect::new(
                x + (n % 2) as f64 * (TILE_W + 6.0),
                y + head + 6.0 + (n / 2) as f64 * (TILE_H + 6.0),
                TILE_W,
                TILE_H,
            );
            let look = if on {
                Look::Filled(mix(p.select, p.panel, 0.25))
            } else {
                Look::Flat
            };
            d.button(&r, look, Act::Do(Cmd::SetTheme(t)), "");
            d.named(t.name());
            d.is_on(on);
            theme_picture(d, t, (r.x + 8.0, r.y + 8.0));
            let mid = r.y + 8.0 + 84.0 + 6.0 + 11.0;
            d.centred(t.name(), 13.0, on, p.fg, r.x + TILE_W / 2.0, mid);
        }
        at
    }

    /// A list `tall` high seen through `r`, drawn by `f` from its top left corner.
    fn list(&mut self, d: &Pen, name: &'static str, r: &Rect, tall: f64, f: impl FnOnce(&Pen)) {
        if self.list.name != name {
            self.list = super::ui::List {
                name,
                ..Default::default()
            };
        }
        self.list.most = (tall - r.h).max(0.0);
        self.list.by = self.list.by.clamp(0.0, self.list.most);
        let (x, y) = d.off.get();
        self.list.r = Rect::new(r.x + x, r.y + y, r.w, r.h);
        self.list.drawn = true;
        d.scrolled(r, self.list.by, || f(d));
        if self.list.most > 0.0 {
            let h = (r.h * r.h / tall).max(24.0);
            let y = r.y + (r.h - h) * self.list.by / self.list.most;
            let bar = Rect::new(r.right() - 3.0, y, 3.0, h);
            d.g.fill_round(&bar, 1.5, d.p.fg, 0.3);
        }
    }

    // ---------- Over the canvas ----------

    /// Everything placed over the canvas where the cards (or the pointer) are. Gives what
    /// needs a shadow.
    pub fn overlay(&mut self, d: &Pen) -> Vec<Rect> {
        let mut floats = vec![];
        let (w, h) = self.app.view_size();
        let t = d.p.theme;
        if let (Some(r), Some(e)) = (self.app.editor_rect(), self.app.editor.clone())
            && let Some(it) = self.app.doc.item(&e.id).cloned()
        {
            self.editor_view(d, &e, &it, &r);
        }
        if let Some(b) = self.app.bar() {
            bar_view(&self.app, d, &b, &mut floats);
        }
        self.rail(d);
        if t != Theme::Nodes {
            let r = Rect::new(w - 16.0 - ZOOM_W, h - 62.0, ZOOM_W, 46.0);
            d.panel(&r);
            self.zoom_buttons(d, r.x + 5.0, r.y + 5.0);
        }
        if t == Theme::Sketch && w >= SKETCH_WIDE {
            let l = label(&progress::plan(&self.app.doc).summary(), 14.0, false, None);
            l.paint(d.g, (24.0, h - 46.0), d.p.quiet, 1.0);
        }
        if let Some(s) = self.app.spot.clone() {
            floats.push(self.spot_view(d, &s));
        }
        match self.app.panel {
            Some(Panel::Maps) => floats.push(self.maps_view(d)),
            Some(Panel::Themes) => floats.push(self.themes_view(d)),
            None => {}
        }
        // The panels at the edges.
        floats.extend(rail_rect(t, w, h));
        if t != Theme::Nodes {
            floats.push(Rect::new(w - 16.0 - ZOOM_W, h - 62.0, ZOOM_W, 46.0));
        }
        if let Some(t) = &self.app.toast {
            toast_view(d, t, w, h);
        }
        floats
    }

    /// Editing a card in place: a text box over its title, or over the text under it, as
    /// big as it is on the card.
    fn editor_view(&mut self, d: &Pen, e: &Editor, it: &Item, r: &Rect) {
        let (p, z) = (&d.p, self.app.cam.zoom);
        let body = e.in_body;
        let (text, style) = match (body, e.kind) {
            (true, _) => (&e.body, Style::Body),
            (_, CardKind::Title) => (&e.title, Style::Title),
            _ => (&e.title, Style::Head),
        };
        let (lines, _) = space::shown_lines(it);
        let rtl = crate::text::rtl(text);
        let (x, y, wide) = if body {
            let wide = space::card_w(it) - 2.0 * space::PAD;
            (space::PAD, space::body_top(it, lines), wide)
        } else {
            let end = if space::rtl(it) {
                space::CHECK_ROOM
            } else {
                0.0
            };
            (space::PAD + end, space::title_top(it), space::title_w(it))
        };
        let Some(f) = self.app.editor_face() else {
            return;
        };
        let b = TextBox {
            focus: if body { Focus::Body } else { Focus::Title },
            text,
            hint: if body { "Add some text" } else { "Title" },
            at: (r.x + x * z, r.y + y * z),
            zoom: z,
            ink: if body { f.body } else { f.ink },
            how: How {
                size: style.size_for(rtl),
                strong: !body,
                code: 14.0,
                w: wide,
                cut: false,
                rtl,
            },
        };
        let l = b.lay(self);
        let tall = l.size().1;
        // More than the card shows: the box reaches past it, on a piece of its own.
        let edge = if body {
            r.h / z - 8.0
        } else {
            space::body_top(it, lines)
        };
        if y + tall > edge + 2.0 {
            let fill = editor_fill(&f, e);
            let r = Rect::new(r.x, r.y + y * z - 8.0, r.w, tall * z + 18.0);
            d.boxed(&r, p.btn_radius.min(8.0), fill, p.select, 2.0);
        }
        b.draw(self, d, l);
    }

    fn spot_view(&mut self, d: &Pen, s: &Spot) -> Rect {
        let p = &d.p;
        let tall_of = |sub: &str| match (sub.is_empty(), p.theme) {
            (true, _) => 38.0,
            (_, Theme::Sketch) => 58.0,
            _ => 50.0,
        };
        let (mut tall, mut section) = (0.0f64, "");
        for r in &s.rows {
            if r.section != section {
                section = r.section;
                tall += 26.0;
            }
            tall += tall_of(&r.sub);
        }
        let (vw, vh) = self.app.view_size();
        // Room for the list as it is before anything's typed, so it doesn't jump.
        let ceiling = p.theme.insets()[1];
        let most = 430.0f64.min(vh - ceiling - 16.0);
        let h = tall.min(most - 68.0).max(40.0) + 68.0;
        let (x, y) = s.at;
        let left = x.min(vw - SPOT_W - 8.0).max(8.0);
        // Below the pointer, or above it when there's more room there.
        let top = if y + most + 8.0 <= vh {
            y
        } else if y - most >= ceiling + 8.0 {
            y - h
        } else {
            (vh - most - 8.0).max(ceiling + 8.0)
        };
        let at = Rect::new(left, top, SPOT_W, h);
        d.panel(&at);
        let pad = 8.0 + p.edge_w;
        let w = at.w - 2.0 * pad;
        let hint = if s.rows.iter().any(|r| r.section == "Actions") {
            "Name a new card, or find one"
        } else {
            "Name the next card, or find one to connect to"
        };
        let field = Rect::new(at.x + pad, at.y + pad, w, 38.0);
        self.field(d, Focus::Spot, &s.text, hint, &field);
        let start = field.bottom() + 6.0;
        let list = Rect::new(field.x, start, w, at.bottom() - pad - start);
        // The row picked with the keys stays in sight.
        if std::mem::take(&mut self.follow) {
            let (mut y, mut section) = (0.0, "");
            for (n, r) in s.rows.iter().enumerate() {
                let above = y;
                if r.section != section {
                    section = r.section;
                    y += 26.0;
                }
                y += tall_of(&r.sub);
                if n == s.on {
                    self.list.by = self.list.by.min(above).max(y - list.h);
                }
            }
        }
        self.list(d, "spot", &list, tall, |d| {
            let (mut y, mut section) = (0.0, "");
            for (n, r) in s.rows.iter().enumerate() {
                if r.section != section {
                    section = r.section;
                    d.text(section, 12.0, false, p.quiet, 12.0, y + 15.0, None);
                    y += 26.0;
                }
                let h = tall_of(&r.sub);
                let b = Rect::new(0.0, y + 1.0, w, h - 2.0);
                let look = if n == s.on {
                    Look::Filled(mix(p.fg, p.panel, 0.09))
                } else {
                    Look::Flat
                };
                let ink = d.button(&b, look, Act::Spot(n), "");
                let apart = if r.sub.is_empty() { "" } else { ", " };
                d.named(&format!("{}{apart}{}", r.title, r.sub));
                d.icon(r.icon, (20.0, b.mid_y()), 16.0, ink, 1.0);
                let keys = label(&keys_shown(r.keys), 12.0, false, None);
                let room = w - 48.0 - keys.w - 24.0;
                let title = label(&r.title, 14.0, false, Some(room));
                let sub = label(&r.sub, 12.0, false, Some(room));
                let both = title.h + if r.sub.is_empty() { 0.0 } else { sub.h };
                let top = b.mid_y() - both / 2.0;
                title.paint(d.g, (48.0, top), p.fg, 1.0);
                if !r.sub.is_empty() {
                    sub.paint(d.g, (48.0, top + title.h), p.quiet, 1.0);
                }
                let x = w - 12.0 - keys.w;
                keys.paint(d.g, (x, b.mid_y() - keys.h / 2.0), p.quiet, 1.0);
                y += h;
            }
        });
        at
    }

    /// A text box with an edge, in a panel or dialog.
    fn field(&mut self, d: &Pen, focus: Focus, text: &str, hint: &str, r: &Rect) {
        let p = &d.p;
        let on = self.focus == focus;
        let edge = if on { p.select } else { p.panel_edge };
        let fill = mix(p.fg, p.panel, 0.05);
        d.boxed(r, p.btn_radius.min(8.0), fill, edge, p.edge_w);
        d.zone(r, Act::Field, "");
        let rtl = crate::text::rtl(text);
        let size = p.theme.size_for(size(p.theme, 14.0), rtl);
        let wide = r.w - 20.0 - 2.0 * p.edge_w;
        let how = How {
            size,
            strong: false,
            code: size,
            w: 1e5,
            cut: false,
            rtl: false,
        };
        // As wide as what's in it, when that's more than there's room for.
        let whole = Layout::new(&Rich::plain(text), &how).size().0 + 4.0;
        let w = whole.max(wide);
        let mut b = TextBox {
            focus,
            text,
            hint,
            at: (r.x + 10.0 + p.edge_w, 0.0),
            zoom: 1.0,
            ink: p.fg,
            how: How { w, rtl, ..how },
        };
        let l = b.lay(self);
        b.at.1 = r.mid_y() - l.size().1 / 2.0;
        if on && w > wide {
            // The caret stays in sight.
            let x = l.caret(&self.shown, self.caret_shown(), w, rtl).0;
            let by = self.slide.clamp(x - wide, x).clamp(0.0, w - wide);
            self.slide = by;
            b.at.0 -= by;
        } else {
            self.slide = 0.0;
        }
        let inside = Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h);
        d.g.clip(&inside, || b.draw(self, d, l));
    }

    // ---------- The tools ----------

    /// The button for a tool, `k` across.
    fn pick(&self, d: &Pen, t: Tool, x: f64, y: f64, k: f64) {
        let (g, tip) = match t {
            Tool::Select => ("\u{E8B0}", "Select and move (V)"),
            Tool::Hand => ("\u{E7C2}", "Look around (H)"),
            Tool::Cut => ("\u{E8C6}", "Cut connections (C)"),
        };
        let on = self.app.tool == t;
        let r = Rect::new(x, y, k, k);
        d.tool(&r, g, 17.0, on, Act::Do(Cmd::SetTool(t)), tip);
    }

    /// The button that adds a card: a plus, or with its name when it's `wide`.
    fn add(&self, d: &Pen, x: f64, y: f64, wide: f64, k: f64) {
        let p = &d.p;
        let mut r = Rect::new(x, y, wide, k);
        if p.theme == Theme::Bold {
            // Its box has an edge already.
            r = r.grow(3.0);
        }
        d.button(&r, Look::Main, Act::Do(Cmd::AddCard), "Add a card (Space)");
        let (cx, mid) = (x + wide / 2.0, y + k / 2.0);
        if wide > k {
            let w = label("Add card", 14.0, true, None).w;
            let x = cx - (w + 24.0) / 2.0;
            d.icon("\u{E710}", (x + 7.5, mid), 15.0, p.on_add, 1.0);
            d.text("Add card", 14.0, true, p.on_add, x + 24.0, mid, None);
        } else {
            d.icon("\u{E710}", (cx, mid), 15.0, p.on_add, 1.0);
        }
    }

    /// Undo or redo.
    fn step(&self, d: &Pen, redo: bool, x: f64, y: f64, k: f64) {
        let r = Rect::new(x, y, k, k);
        let (can, g, tip, c) = if redo {
            (self.app.can_redo(), "\u{E7A6}", "Redo (Ctrl+Y)", Cmd::Redo)
        } else {
            (self.app.can_undo(), "\u{E7A7}", "Undo (Ctrl+Z)", Cmd::Undo)
        };
        if can {
            d.tool(&r, g, 17.0, false, Act::Do(c), tip);
        } else {
            d.off(&r, g, 17.0);
        }
    }

    fn picture(&self, d: &Pen, x: f64, y: f64, k: f64) {
        let r = Rect::new(x, y, k, k);
        let act = Act::Do(Cmd::AddImage);
        d.tool(&r, "\u{E8B9}", 17.0, false, act, "Add pictures");
    }

    /// The tools over the canvas, where the theme has them there.
    fn rail(&self, d: &Pen) {
        let p = &d.p;
        let (w, h) = self.app.view_size();
        let Some(r) = rail_rect(p.theme, w, h) else {
            return;
        };
        match p.theme {
            Theme::Studio => {
                d.panel(&r);
                let k = studio_tool(h);
                let (x, mut y) = (r.x + 7.0, r.y + 7.0);
                let mut next = || {
                    y += k + 2.0;
                    y - k - 2.0
                };
                self.add(d, x, next(), k, k);
                for t in [Tool::Select, Tool::Hand, Tool::Cut] {
                    self.pick(d, t, x, next(), k);
                }
                self.picture(d, x, next(), k);
                let line = Rect::new(x + 4.0, y + 3.0, k - 8.0, 1.0);
                d.g.fill_rect(&line, p.panel_edge, 1.0);
                let y = y + 9.0;
                self.step(d, false, x, y, k);
                self.step(d, true, x, y + k + 2.0, k);
            }
            Theme::Bold => {
                d.panel(&r);
                let k = 46.0;
                let (mut x, y) = (r.x + 3.0, r.y + 3.0);
                for t in [Tool::Select, Tool::Hand, Tool::Cut] {
                    self.pick(d, t, x + bold_add(w), y, k);
                    x += k;
                }
                let x = x + bold_add(w);
                self.picture(d, x, y, k);
                self.step(d, false, x + k, y, k);
                self.step(d, true, x + 2.0 * k, y, k);
                self.add(d, r.x + 3.0, y, bold_add(w), k);
            }
            _ => self.sketch_tools(d, r.x, r.y),
        }
    }

    /// Sketchbook's tools: at the top, or at the bottom of a narrow window.
    fn sketch_tools(&self, d: &Pen, x: f64, y: f64) {
        d.panel(&Rect::new(x, y, SKETCH_W, 50.0));
        let k = 40.0;
        let (y, mut x) = (y + 5.0, x + 5.0);
        let mut next = || {
            x += k + 2.0;
            x - k - 2.0
        };
        self.pick(d, Tool::Select, next(), y, k);
        self.pick(d, Tool::Hand, next(), y, k);
        self.add(d, next(), y, k, k);
        let r = Rect::new(next(), y, k, k);
        let title = Act::Do(Cmd::AddTitle);
        d.tool(
            &r,
            "\u{E8D2}",
            17.0,
            false,
            title,
            "Add a title (Ctrl+Shift+M)",
        );
        self.picture(d, next(), y, k);
        self.pick(d, Tool::Cut, next(), y, k);
        self.step(d, false, next(), y, k);
        self.step(d, true, next(), y, k);
    }

    /// Node studio's bar under the canvas.
    pub fn bottom_bar(&self, d: &Pen, w: f64, h: f64) {
        let p = &d.p;
        let bar = Rect::new(0.0, h - BOTTOM, w, BOTTOM);
        d.g.fill_rect(&bar, p.panel, 1.0);
        d.zone(&bar, Act::Nothing, "");
        let k = TOOL - 2.0;
        let y = bar.y + (BOTTOM - k) / 2.0;
        let line = |x: f64| {
            let r = Rect::new(x + 3.0, bar.mid_y() - 10.0, 1.0, 20.0);
            d.g.fill_rect(&r, p.panel_edge, 1.0);
        };
        self.add(d, 12.0, y, ADD_W, k);
        line(12.0 + ADD_W + 2.0);
        let mut x = 12.0 + ADD_W + 11.0;
        for t in [Tool::Select, Tool::Hand, Tool::Cut] {
            self.pick(d, t, x, y, k);
            x += k + 2.0;
        }
        self.picture(d, x, y, k);
        let zoom = w - 12.0 - (ZOOM_W - 10.0);
        self.zoom_buttons(d, zoom, bar.mid_y() - BTN / 2.0);
        line(zoom - 9.0);
        self.step(d, true, zoom - 11.0 - k, y, k);
        self.step(d, false, zoom - 13.0 - 2.0 * k, y, k);
    }

    fn zoom_buttons(&self, d: &Pen, x: f64, y: f64) {
        let p = &d.p;
        let b = |x: f64, g: &str, tip: &str, c: Cmd| {
            d.small(x, y, g, 14.0, false, Act::Do(c), tip);
        };
        b(x, "\u{E738}", "Zoom out (Ctrl+-)", Cmd::ZoomOut);
        let at = x + BTN + 2.0;
        let w = ZOOM_W - 10.0 - 3.0 * (BTN + 2.0);
        let r = Rect::new(at, y, w, BTN);
        d.button(&r, Look::Flat, Act::Menu(Menu::View), "");
        let zoom = format!("{:.0}%", self.app.cam.zoom * 100.0);
        d.named(&format!("Zoom, {zoom}"));
        d.centred(&zoom, 13.0, false, p.fg, at + w / 2.0, r.mid_y());
        let x = at + w + 2.0;
        b(x, "\u{E710}", "Zoom in (Ctrl++)", Cmd::ZoomIn);
        let fit = Cmd::ZoomFit;
        b(x + BTN + 2.0, "\u{E9A6}", "Zoom to fit (Ctrl+0)", fit);
    }

    // ---------- Over everything ----------

    pub fn dialog(&mut self, d: &Pen, w: f64, h: f64) {
        let Some(dialog) = self.app.dialog.clone() else {
            return;
        };
        let p = &d.p;
        let all = Rect::new(0.0, 0.0, w, h);
        d.g.fill_rect(&all, (0.0, 0.0, 0.0), if p.dark { 0.55 } else { 0.35 });
        d.zone(&all, Act::Nothing, "");
        let pad = 24.0 + p.edge_w;
        let about = "An interactive space for mapping out any project.";
        let version = format!("Version {} · Issa Al Jawad", env!("CARGO_PKG_VERSION"));
        let keys = || SHORTCUTS.iter().chain([&MORE_KEYS]);
        let rows = keys().map(|s| 34.0 + s.1.len() as f64 * 26.0);
        let list_h: f64 = rows.sum();
        let (title, wide, text) = match &dialog {
            Dialog::Name { heading, .. } => (heading.to_string(), 340.0, None),
            Dialog::DeleteRoadmap { name, body, .. } => (
                format!("Delete “{name}”?"),
                400.0,
                Some(words(body, 14.0, 400.0)),
            ),
            Dialog::Shortcuts => ("Keyboard Shortcuts".to_string(), 420.0, None),
            Dialog::About => (
                "Roadmap".to_string(),
                400.0,
                Some(words(about, 14.0, 400.0)),
            ),
        };
        let text_h = text.as_ref().map_or(0.0, |t| t.size().1);
        let inside = match &dialog {
            Dialog::Name { .. } => 38.0,
            Dialog::Shortcuts => list_h.min(h - 230.0).min(440.0),
            Dialog::About => text_h + 30.0,
            _ => text_h,
        };
        let head = label(&title, 20.0, true, Some(wide));
        let (bw, bh) = (
            wide + 2.0 * pad,
            head.h + 14.0 + inside + 26.0 + 36.0 + 2.0 * pad,
        );
        let r = Rect::new(
            ((w - bw) / 2.0).round(),
            ((h - bh) / 2.0).round().max(8.0),
            bw,
            bh,
        );
        d.shade(&r, 24.0);
        d.panel(&r);
        let (x, y) = (r.x + pad, r.y + pad);
        head.paint(d.g, (x, y), p.fg, 1.0);
        let y = y + head.h + 14.0;
        if let Some(t) = &text {
            d.g.text(t, (x, y), 1.0, p.fg, 1.0);
        }
        match &dialog {
            Dialog::Name { text, hint, .. } => {
                let field = Rect::new(x, y, wide, 38.0);
                self.field(d, Focus::Name, text, hint, &field);
            }
            Dialog::About => {
                let mid = y + text_h + 20.0;
                d.text(&version, 14.0, false, p.quiet, x, mid, None);
            }
            Dialog::Shortcuts => {
                let list = Rect::new(x, y, wide, inside);
                self.list(d, "keys", &list, list_h, |d| {
                    let mut y = 0.0;
                    for (section, items) in keys() {
                        d.text(section, 14.0, true, p.fg, 0.0, y + 20.0, None);
                        y += 34.0;
                        for (what, keys) in *items {
                            d.text(what, 13.0, false, p.fg, 0.0, y + 13.0, None);
                            let l = label(&keys_shown(keys), 13.0, false, None);
                            let at = (wide - 16.0 - l.w, y + 13.0 - l.h / 2.0);
                            l.paint(d.g, at, p.quiet, 1.0);
                            y += 26.0;
                        }
                    }
                });
            }
            Dialog::DeleteRoadmap { .. } => {}
        }
        // The buttons share the width; the main one is coloured.
        let y = r.bottom() - pad - 36.0;
        let half = (wide - 8.0) / 2.0;
        let button = |x: f64, name: &str, main: bool, yes: bool| {
            let r = Rect::new(x, y, half, 36.0);
            let look = if main { Look::Main } else { Look::Plain };
            let ink = d.button(&r, look, Act::Answer(yes), "");
            d.named(name);
            d.centred(name, 14.0, false, ink, x + half / 2.0, r.mid_y());
        };
        let right = x + half + 8.0;
        match &dialog {
            Dialog::Name { .. } => {
                button(x, "Save", true, true);
                button(right, "Cancel", false, false);
            }
            Dialog::DeleteRoadmap { .. } => {
                button(x, "Delete", false, true);
                button(right, "Cancel", true, false);
            }
            _ => button(right, "Close", false, false),
        }
    }

    /// The open menu, and the menus that are open from it.
    pub fn menu(&mut self, d: &Pen, w: f64, h: f64) {
        let Some(m) = &mut self.menu else { return };
        // A press anywhere else only closes it.
        d.zone(&Rect::new(0.0, 0.0, w, h), Act::Nothing, "");
        let Open { rows, path, at, .. } = m;
        let mut from = *at;
        let mut rows = &rows[..];
        for level in 0..=path.len() {
            let on = path.get(level).copied();
            let r = menu_rect(&d.p, rows, &from, level > 0, w, h);
            d.shade(&r.0, 14.0);
            from = menu_rows(d, rows, &r, &path[..level], on);
            match on.map(|n| &rows[n]) {
                Some(Row::Sub(_, more)) if m.opened > level => rows = more,
                _ => break,
            }
        }
    }

    pub fn tip_view(&self, d: &Pen, w: f64, h: f64) {
        let Some((text, at)) = self.tip_shown() else {
            return;
        };
        let p = &d.p;
        let text = keys_shown(&text);
        let l = label(&text, 12.0, false, Some(w - 40.0));
        let edge = p.edge_w.min(2.0);
        let size = (l.w + 16.0 + 2.0 * edge, l.h + 10.0 + 2.0 * edge);
        // Under what it's about, or over it at the bottom of the window; beside a tool of
        // Studio's, as the next one is under it.
        let x = (at.x + at.w / 2.0 - size.0 / 2.0)
            .min(w - size.0 - 8.0)
            .max(8.0);
        let mut y = at.bottom() + 8.0;
        if y + size.1 > h - 4.0 {
            y = at.y - size.1 - 8.0;
        }
        let rail = rail_rect(p.theme, w, h).filter(|_| p.theme == Theme::Studio);
        let (x, y) = match rail {
            Some(r) if r.contains(at.x, at.y) => (r.right() + 8.0, at.mid_y() - size.1 / 2.0),
            _ => (x, y),
        };
        let r = Rect::new(x, y, size.0, size.1);
        let rad = p.btn_radius.min(6.0);
        d.shade(&r, 8.0);
        d.boxed(&r, rad, p.panel, p.panel_edge, edge);
        l.paint(d.g, (x + 8.0 + edge, y + 5.0 + edge), p.fg, 1.0);
    }
}

/// How big menu `rows` is and where, opened from `from` (beside it when it's from another
/// menu, else under it); and how tall its rows are.
fn menu_rect(p: &Palette, rows: &[Row], from: &Rect, beside: bool, w: f64, h: f64) -> (Rect, f64) {
    let pad = if p.theme == Theme::Bold { 0.0 } else { 4.0 } + p.edge_w;
    let wide = rows.iter().map(|r| match r {
        Row::Do(s, _) => label(s, 14.0, false, None).w + 28.0,
        Row::Sub(s, _) => label(s, 14.0, false, None).w + 52.0,
        Row::Line => 0.0,
    });
    let wide = wide.fold(140.0, f64::max).ceil() + 2.0 * pad;
    let lines = rows.iter().filter(|r| **r == Row::Line).count() as f64;
    let items = rows.len() as f64 - lines;
    // Closer together when there's no room for them all.
    let row = ((h - 16.0 - 2.0 * pad - lines * 9.0) / items).min(32.0);
    let tall = items * row + lines * 9.0 + 2.0 * pad;
    let (mut x, mut y) = if beside {
        (from.right() + pad - 2.0, from.y - pad)
    } else {
        (from.x, from.bottom() + 4.0)
    };
    if x + wide > w - 8.0 {
        x = if beside {
            from.x - wide - pad + 2.0
        } else {
            from.right() - wide
        };
    }
    if !beside && y + tall > h - 8.0 && from.y - tall - 4.0 >= 8.0 {
        y = from.y - tall - 4.0;
    }
    x = x.min(w - wide - 8.0).max(8.0);
    y = y.min(h - tall - 8.0).max(8.0);
    (Rect::new(x, y, wide, tall), row)
}

/// Draws one menu; gives where its open row is.
fn menu_rows(
    d: &Pen,
    rows: &[Row],
    (r, row_h): &(Rect, f64),
    path: &[usize],
    on: Option<usize>,
) -> Rect {
    let p = &d.p;
    let bold = p.theme == Theme::Bold;
    d.panel(r);
    let pad = if bold { 0.0 } else { 4.0 } + p.edge_w;
    let (x, w) = (r.x + pad, r.w - 2.0 * pad);
    let mut y = r.y + pad;
    let mut open = *r;
    for (n, row) in rows.iter().enumerate() {
        let (Row::Do(name, _) | Row::Sub(name, _)) = row else {
            let line = Rect::new(r.x + p.edge_w, y + 4.0, r.w - 2.0 * p.edge_w, 1.0);
            d.g.fill_rect(&line, p.fg, if bold { 1.0 } else { 0.12 });
            y += 9.0;
            continue;
        };
        let b = Rect::new(x, y, w, *row_h);
        if on == Some(n) {
            let (c, a) = if bold { (p.canvas, 1.0) } else { (p.fg, 0.08) };
            d.g.fill_round(&b, p.btn_radius.min(6.0), c, a);
            open = b;
        }
        d.text(name, 14.0, false, p.fg, x + 12.0, b.mid_y(), None);
        if let Row::Sub(..) = row {
            d.icon(
                "\u{E76C}",
                (b.right() - 14.0, b.mid_y()),
                12.0,
                p.quiet,
                1.0,
            );
        }
        let mut whole = path.to_vec();
        whole.push(n);
        d.zone(&b, Act::Item(whole), "");
        d.named(name);
        y += row_h;
    }
    open
}

/// A text box being drawn.
struct TextBox<'a> {
    focus: Focus,
    text: &'a str,
    hint: &'a str,
    at: Pt,
    zoom: f64,
    ink: Rgb,
    how: How,
}

impl TextBox<'_> {
    /// Its text laid out, with what's being composed in it.
    fn lay(&self, ui: &mut Ui) -> Rc<Layout> {
        let mut s = self.text.to_string();
        if ui.focus == self.focus {
            ui.field.follow(self.text);
            s.insert_str(ui.field.caret, &ui.field.composing);
        }
        let l = Layout::new(&Rich::plain(&s), &self.how);
        ui.shown = s;
        Rc::new(l)
    }

    fn draw(&self, ui: &mut Ui, d: &Pen, l: Rc<Layout>) {
        let (at, z) = (self.at, self.zoom);
        let on = ui.focus == self.focus;
        let place = |(x, y, w, h): (f64, f64, f64, f64)| {
            Rect::new(at.0 + x * z, at.1 + y * z, w * z, h * z)
        };
        let s = ui.shown.clone();
        let f = &ui.field;
        let marked = on && f.composing.is_empty() && f.caret != f.anchor;
        let picked = pick(&d.p);
        if marked {
            let (a, b) = f.selected();
            for c in l.covers(&s, a, b) {
                d.g.fill_rect(&place(c), picked, 1.0);
            }
        }
        if s.is_empty() {
            let (size, strong) = (self.how.size, self.how.strong);
            let hint = Layout::new(
                &Rich::plain(self.hint),
                &How {
                    size,
                    strong,
                    cut: true,
                    ..self.how
                },
            );
            d.g.text(&hint, at, z, self.ink, 0.62);
        } else {
            d.g.text(&l, at, z, self.ink, 1.0);
        }
        if marked {
            // Selected letters are white.
            let (a, b) = f.selected();
            for c in l.covers(&s, a, b) {
                d.g.clip(&place(c), || d.g.text(&l, at, z, (1.0, 1.0, 1.0), 1.0));
            }
        }
        if on {
            for c in l.covers(&s, f.caret, f.caret + f.composing.len()) {
                let r = place(c);
                let line = Rect::new(r.x, r.bottom() - 2.0, r.w, 1.0);
                d.g.fill_rect(&line, self.ink, 0.8);
            }
            let i = ui.caret_shown();
            let (x, y, h) = l.caret(&s, i, self.how.w, self.how.rtl);
            let w = 1.5f64.max(z);
            let caret = Rect::new(at.0 + x * z - w / 2.0, at.1 + y * z, w, h * z);
            if ui.blink && !marked && ui.on.is_none() {
                d.g.fill_rect(&caret, self.ink, 1.0);
            }
            let (ox, oy) = d.off.get();
            ui.geo = Some(Geo {
                l: l.clone(),
                at: (at.0 + ox, at.1 + oy),
                zoom: z,
                caret: Rect::new(caret.x + ox, caret.y + oy, caret.w, caret.h),
            });
        }
        if matches!(self.focus, Focus::Title | Focus::Body) {
            let (w, h) = (self.how.w * z, l.size().1 * z);
            d.zone(&Rect::new(at.0, at.1, w, h), Act::Field, "");
        }
    }
}

/// The toolbar over the selection.
fn bar_view(a: &App, d: &Pen, b: &Bar, floats: &mut Vec<Rect>) {
    let p = &d.p;
    let many = b.count > 1;
    // Around the buttons: 4 of room, and the panel's edge.
    let round = 2.0 * (4.0 + p.edge_w);
    let group = many || b.whole;
    let buttons = 4 + [b.tickable, many, group, b.locked]
        .iter()
        .filter(|x| **x)
        .count();
    let w = if many { 66.0 } else { 0.0 } + buttons as f64 * (BTN + 2.0) - 2.0 + round;
    let h = BTN + round;
    let Some((left, top)) = a.bar_spot(w, h) else {
        return;
    };
    let r = Rect::new(left, top, w, h);
    d.panel(&r);
    floats.push(r);
    let (mut x, y) = (left + round / 2.0, top + round / 2.0);
    if many {
        let s = format!("{} cards", b.count);
        d.centred(&s, 12.0, false, p.quiet, x + 32.0, r.mid_y());
        x += 66.0;
    }
    let mut next = || {
        x += BTN + 2.0;
        Rect::new(x - BTN - 2.0, y, BTN, BTN)
    };
    if b.tickable {
        let tip = if b.done {
            "Mark as not done"
        } else {
            "Mark as done"
        };
        let act = Act::Do(Cmd::ToggleDone);
        d.tool(&next(), "\u{E73E}", 16.0, b.done, act, tip);
    }
    let dot = match b.color.as_deref() {
        Some("") => mix(p.fg, p.panel, 0.25),
        Some(c) => p.color(c),
        None => mix(p.fg, p.panel, 0.5),
    };
    let drawn = |r: Rect, on: bool, act: Act, tip: &str| {
        d.button(&r, if on { Look::On } else { Look::Flat }, act, tip);
        if on {
            d.is_on(true);
        }
        (r.x + BTN / 2.0, r.mid_y())
    };
    let colors = Act::Bar(BarMore::Colors);
    let at = drawn(next(), a.more == BarMore::Colors, colors, "Colour");
    swatch(d, dot, false, at);
    if many {
        let on = a.more == BarMore::Align;
        let at = drawn(next(), on, Act::Bar(BarMore::Align), "Line up");
        align_icon(d, "left", at, if on { p.on_fg } else { p.fg });
    }
    if group {
        let (tip, c) = if b.whole {
            ("Ungroup (Ctrl+Shift+G)", Cmd::Ungroup)
        } else {
            ("Group (Ctrl+G)", Cmd::Group)
        };
        d.tool(&next(), "\u{F168}", 16.0, b.whole, Act::Do(c), tip);
    }
    if b.locked {
        let act = Act::Do(Cmd::ToggleLock);
        d.tool(&next(), "\u{E72E}", 16.0, true, act, "Unlock (Ctrl+L)");
    }
    let act = Act::Do(Cmd::Duplicate);
    d.tool(&next(), "\u{E8C8}", 16.0, false, act, "Duplicate (Ctrl+D)");
    let act = Act::Do(Cmd::Delete);
    d.tool(&next(), "\u{E74D}", 16.0, false, act, "Delete (Del)");
    let act = Act::Menu(Menu::Card);
    d.tool(&next(), "\u{E712}", 16.0, false, act, "More");

    let n = match a.more {
        BarMore::Nothing => return,
        BarMore::Colors => COLORS.len() + 1,
        BarMore::Align => ALIGNS.len(),
    };
    let w2 = n as f64 * (BTN + 2.0) - 2.0 + round;
    // Above the toolbar, or below when there's no room there.
    let y2 = if top > h + 12.0 + p.theme.insets()[1] {
        top - h - 6.0
    } else {
        top + h + 6.0
    };
    let x2 = left.min(a.view_size().0 - w2 - 8.0).max(8.0);
    let r = Rect::new(x2, y2, w2, h);
    d.panel(&r);
    floats.push(r);
    let spot = |n: usize| {
        let x = x2 + round / 2.0 + n as f64 * (BTN + 2.0);
        Rect::new(x, y2 + round / 2.0, BTN, BTN)
    };
    if a.more == BarMore::Align {
        for (n, (how, tip)) in ALIGNS.into_iter().enumerate() {
            let at = drawn(spot(n), false, Act::Do(Cmd::Align(how)), tip);
            align_icon(d, how, at, p.fg);
        }
        return;
    }
    let none = std::iter::once(("", "No colour"));
    for (n, (id, name)) in none.chain(COLORS.iter().map(|c| (c.0, c.1))).enumerate() {
        let c = if id.is_empty() {
            mix(p.fg, p.panel, 0.25)
        } else {
            p.color(id)
        };
        let at = drawn(spot(n), false, Act::Do(Cmd::SetColor(id)), name);
        d.is_on(b.color.as_deref() == Some(id));
        swatch(d, c, b.color.as_deref() == Some(id), at);
    }
}

/// A dot of colour, ringed when it's the one in use.
fn swatch(d: &Pen, c: Rgb, on: bool, at: Pt) {
    let (a, w) = if on { (0.9, 2.0) } else { (0.2, 1.0) };
    d.g.fill_circle(at, 9.0, c, 1.0);
    d.g.stroke_circle(at, 9.0 - w / 2.0, d.p.fg, a, w);
}

/// A 16-pixel picture of a way of lining cards up: a guide, and two cards along it.
fn align_icon(d: &Pen, how: &str, at: Pt, c: Rgb) {
    for (x, y, w, h) in align_bars(how) {
        let r = Rect::new(at.0 - 8.0 + x, at.1 - 8.0 + y, w, h);
        d.g.fill_round(&r, 0.5, c, 0.9);
    }
}

/// A small bar with `part` of it filled in.
fn bar_of(d: &Pen, x: f64, mid: f64, part: f64) {
    let p = &d.p;
    let bold = p.theme == Theme::Bold;
    let (w, h) = (44.0, if bold { 10.0 } else { 4.0 });
    let (rad, edge) = if bold { (0.0, 2.0) } else { (2.0, 0.0) };
    let r = Rect::new(x, mid - h / 2.0, w, h);
    d.boxed(&r, rad, mix(p.fg, p.panel, 0.18), p.fg, edge);
    let fill = if part >= 1.0 { p.done } else { p.accent };
    let full = (w - 2.0 * edge) * part.clamp(0.0, 1.0);
    if full > 0.0 {
        let r = Rect::new(x + edge, r.y + edge, full, h - 2.0 * edge);
        d.g.fill_round(&r, rad, fill, 1.0);
    }
}

fn toast_view(d: &Pen, t: &Toast, w: f64, h: f64) {
    let p = &d.p;
    let one = label(&t.text, 14.0, false, None).w;
    let wide = (one + 2.0).min(560.0).min(w - 160.0).ceil();
    let l = words(&t.text, 14.0, wide);
    let undo = label("Undo", 14.0, false, None).w + 28.0;
    let more = if t.undo { undo + 2.0 } else { 0.0 };
    let round = 2.0 * (8.0 + p.edge_w);
    let tall = (l.size().1 + 10.0 + 2.0 * p.edge_w).max(44.0);
    // Clear of what's at the bottom in this theme.
    let under = match p.theme {
        Theme::Studio | Theme::Nodes => 20.0,
        _ => 78.0,
    };
    let full = wide + 16.0 + more + round;
    let r = Rect::new(((w - full) / 2.0).round(), h - under - tall, full, tall);
    d.shade(&r, 14.0);
    d.panel(&r);
    let x = r.x + round / 2.0 + 8.0;
    d.g.text(&l, (x, r.mid_y() - l.size().1 / 2.0), 1.0, p.fg, 1.0);
    if t.undo {
        let b = Rect::new(x + wide + 10.0, r.mid_y() - 17.0, undo, 34.0);
        d.button(&b, Look::Plain, Act::Undo, "");
        d.named("Undo");
        d.centred("Undo", 14.0, false, p.fg, b.x + undo / 2.0, b.mid_y());
    }
}

/// A little roadmap drawn in theme `t`: a title, and a step that's next and one that isn't.
fn theme_picture(d: &Pen, t: Theme, (left, top): Pt) {
    let p = Palette::of(t);
    let all = Rect::new(left, top, 142.0, 84.0);
    let round = if t == Theme::Bold { 0.0 } else { 8.0 };
    d.boxed(&all, round, p.canvas, p.panel_edge, 1.0);
    let block = |x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgb, edge: Option<(Rgb, f64)>| {
        let (e, ew) = edge.unwrap_or((c, 0.0));
        d.boxed(&Rect::new(left + x, top + y, w, h), r, c, e, ew);
    };
    let (r, line) = (
        t.card_radius().min(5.0),
        if t == Theme::Studio { 1.0 } else { 2.0 },
    );
    // The wires, as bent lines.
    for (x, c) in [(38.0, p.next), (103.0, p.wire)] {
        let c = match t {
            Theme::Studio => c,
            Theme::Nodes => p.accent,
            _ => p.wire,
        };
        block(x, 38.0, line, 10.0, 0.0, c, None);
        let (from, to) = if x < 71.0 {
            (x, 71.0)
        } else {
            (71.0, x + line)
        };
        block(from, 37.0, to - from, line, 0.0, c, None);
    }
    block(70.5, 26.0, line, 12.0, 0.0, p.wire, None);
    let cards = [
        (41.0, 10.0, 60.0, 18.0, CardKind::Title, false),
        (12.0, 48.0, 54.0, 25.0, CardKind::Description, true),
        (76.0, 48.0, 54.0, 25.0, CardKind::Description, false),
    ];
    for (x, y, w, h, kind, next) in cards {
        let it = Item {
            kind,
            ..Default::default()
        };
        let at = progress::Progress {
            next,
            step: true,
            ..Default::default()
        };
        let f = face(&p, &it, &at);
        let edge = match f.shape {
            Shape::Round if next => Some((p.next, 1.0)),
            Shape::Round => Some((f.edge, 1.0)),
            Shape::Note | Shape::Node(_) => None,
            Shape::Drawn | Shape::Block => Some((f.edge, 2.0)),
        };
        if f.shape == Shape::Block {
            block(x + 3.0, y + 3.0, w, h, 0.0, p.fg, None);
        }
        block(x, y, w, h, r, f.fill, edge);
        if let Shape::Node(head) = f.shape {
            block(x, y, w, 7.0, 3.0, head, None);
        } else {
            block(x + 7.0, y + 7.0, w * 0.55, 3.0, 1.0, f.ink, None);
        }
        if kind == CardKind::Description {
            block(x + 7.0, y + 14.0, w * 0.7, 2.0, 1.0, f.body, None);
        }
    }
}
