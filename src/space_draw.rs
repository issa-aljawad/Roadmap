//! Painting the space: the canvas, the cards (title cards and description cards) with their
//! labels, checkboxes and ports, the wires between them, the groups, the selection box, and
//! the minimap, each the way the theme in use has it (see `theme`).

use crate::gfx::{Gfx, Pt, Rect, Rgb, mix};
use crate::model::{CardKind, Group, Item, Roadmap};
use crate::progress::{Plan, Progress};
use crate::space::{self, Camera, Hit, Part, Sel, Side};
use crate::text::{self as words, Style, label};
use crate::theme::{Face, Palette, Shape, Theme, face};
use std::hash::{DefaultHasher, Hash, Hasher};

pub struct SpaceScene<'a> {
    pub doc: &'a Roadmap,
    /// How far along its cards are.
    pub plan: &'a Plan,
    /// Point out the steps that can start now.
    pub show_next: bool,
    pub cam: &'a Camera,
    pub sel: &'a Sel,
    /// The selected cards (one or more).
    pub picked: &'a [String],
    pub hover: &'a Hit,
    /// Dragging a new wire: from this card's side, to the pointer.
    pub wiring: Option<(usize, Side, f64, f64)>,
    /// Dragging out a selection box (on screen).
    pub marquee: Option<Rect>,
    /// The card being resized, to show its size under it.
    pub resizing: Option<usize>,
    /// Drawing a line to cut wires with (on screen).
    pub cut: &'a [Pt],
    pub connections: bool,
    /// The card being edited in place, and whether that's its text or its title (which
    /// the box on top shows).
    pub editing: Option<(&'a str, bool)>,
    /// What floats over the canvas (toolbars, menus): they get a shadow here.
    pub floats: &'a [Rect],
    pub pal: Palette,
    pub width: f64,
    pub height: f64,
    /// For export: no minimap, labels or ports, and a solid background.
    pub still: bool,
    pub minimap: bool,
    /// The minimap is being dragged: it stays even when everything's in view.
    pub map_held: bool,
}

pub fn paint(g: &Gfx, s: &SpaceScene) {
    let p = s.pal;
    g.clear(p.canvas, 1.0);
    paint_grid(g, s);
    for gr in s.doc.groups.iter().filter(|x| !x.folded) {
        paint_group(g, s, gr);
    }
    if s.connections {
        paint_wires(g, s);
    }
    for gr in s.doc.groups.iter().filter(|x| x.folded) {
        paint_group(g, s, gr);
    }
    let top = match s.sel {
        Sel::Item(id) => s.doc.item_index(id),
        _ => None,
    };
    for i in space::order(s.doc, top) {
        paint_card(g, s, i);
    }
    if s.connections && p.theme == Theme::Nodes {
        paint_plugs(g, s);
    }
    paint_wiring(g, s);
    if s.cut.len() > 1 {
        g.dashed_lines(s.cut, (0.88, 0.2, 0.25), 0.95, 2.0);
    }
    if let Some(m) = s.marquee {
        g.fill_round(&m, 2.0, p.select, 0.12);
        g.stroke_round(&m, 2.0, p.select, 0.9, 1.0);
    }
    if s.doc.items.is_empty() && !s.still {
        let l = label("Start with a card", 22.0, true, None);
        let m = label("Press Space, or double-click anywhere", 14.0, false, None);
        let y = s.height / 2.0 - 26.0;
        l.paint(g, ((s.width - l.w) / 2.0, y), p.fg, 1.0);
        m.paint(g, ((s.width - m.w) / 2.0, y + l.h + 8.0), p.quiet, 1.0);
    }
    if let Some(it) = s.resizing.and_then(|i| s.doc.items.get(i))
        && let Some(wr) = space::rect(it)
    {
        let auto = match (it.height, it.kind) {
            (Some(_), _) => None,
            (None, CardKind::Image) => Some("original shape"),
            (None, _) => Some("fits text"),
        };
        paint_size(g, s, &s.cam.screen_rect(&wr), (wr.w, wr.h), auto);
    }
    if !s.still && s.minimap {
        paint_minimap(g, s);
    }
    for f in s.floats {
        float_shadow(g, &p, f);
    }
}

/// Under a panel over the canvas: a soft shadow, or a hard one.
fn float_shadow(g: &Gfx, p: &Palette, r: &Rect) {
    if p.theme == Theme::Bold {
        g.fill_rect(&Rect::new(r.x + 5.0, r.y + 5.0, r.w, r.h), p.fg, 1.0);
    } else {
        g.shadow(r, p.radius, 16.0, p.dark);
    }
}

fn paint_grid(g: &Gfx, s: &SpaceScene) {
    let p = &s.pal;
    let z = s.cam.zoom;
    let lines = match p.theme {
        Theme::Studio => false,
        Theme::Nodes => true,
        _ => return,
    };
    let mut step = if lines { 32.0 } else { space::GRID };
    while step * z < 16.0 {
        step *= 2.0;
    }
    let (wx0, wy0) = s.cam.world(0.0, 0.0);
    let (wx1, wy1) = s.cam.world(s.width, s.height);
    let from = |w: f64| (w / step).floor() * step;
    if lines {
        let mut x = from(wx0);
        while x <= wx1 {
            let r = Rect::new(s.cam.sx(x).round(), 0.0, 1.0, s.height);
            g.fill_rect(&r, p.grid, 1.0);
            x += step;
        }
        let mut y = from(wy0);
        while y <= wy1 {
            let r = Rect::new(0.0, s.cam.sy(y).round(), s.width, 1.0);
            g.fill_rect(&r, p.grid, 1.0);
            y += step;
        }
        return;
    }
    let r = (2.0 * z.sqrt()).clamp(1.2, 2.6);
    let mut wx = from(wx0);
    while wx <= wx1 {
        let mut wy = from(wy0);
        let x = s.cam.sx(wx);
        while wy <= wy1 {
            let dot = Rect::new(x - r / 2.0, s.cam.sy(wy) - r / 2.0, r, r);
            g.fill_round(&dot, r / 2.0, p.grid, 1.0);
            wy += step;
        }
        wx += step;
    }
}

/// An open arrowhead at `p`, pointing into the card through `side`.
fn arrow(g: &Gfx, p: Pt, side: Side, size: f64, w: f64, c: Rgb) {
    let (nx, ny) = side.normal();
    // Back from the tip, out of the card; and across.
    let (bx, by) = (p.0 + nx * size, p.1 + ny * size);
    let (ax, ay) = (-ny * size * 0.8, nx * size * 0.8);
    g.lines(&[(bx + ax, by + ay), p, (bx - ax, by - ay)], c, 1.0, w);
}

/// A wire as it's drawn, between the cards numbered `.1` and `.2`.
type Wire = (space::Curve, usize, usize, Side, Side);

fn wires(s: &SpaceScene) -> Vec<Wire> {
    let all = s.doc.links().into_iter().filter_map(|(a, b)| {
        let (ia, ib) = (s.doc.item_index(&a)?, s.doc.item_index(&b)?);
        let (a, b) = (&s.doc.items[ia], &s.doc.items[ib]);
        let (w, sa, sb) = space::link_wire(s.doc, a, b, s.cam)?;
        Some((w, ia, ib, sa, sb))
    });
    all.collect()
}

/// The colour a card's header, and the wires from it, have in Node studio.
fn head_color(s: &SpaceScene, i: usize) -> Rgb {
    match face(&s.pal, &s.doc.items[i], &s.plan.cards[i]).shape {
        Shape::Node(c) => c,
        _ => s.pal.wire,
    }
}

fn paint_wires(g: &Gfx, s: &SpaceScene) {
    let p = s.pal;
    let z = s.cam.zoom;
    let nodes = p.theme == Theme::Nodes;
    for (mut w, ia, ib, sa, sb) in wires(s) {
        let (a, b) = (&s.doc.items[ia], &s.doc.items[ib]);
        let selected = !s.still && matches!(s.sel, Sel::Link(x, y) if *x == a.id && *y == b.id);
        let hovered = !s.still && *s.hover == Hit::Wire(ia, ib);
        let width = match p.theme {
            Theme::Studio => (2.0 * z).clamp(1.1, 2.8),
            Theme::Sketch => (3.0 * z).clamp(1.3, 4.0),
            _ => (4.0 * z).clamp(1.5, 5.0),
        } + if selected || hovered { 1.2 } else { 0.0 };
        // In Studio dark the way to what's next stands out; the rest is quiet.
        let next = p.theme == Theme::Studio && s.show_next && s.plan.cards[ib].next;
        let c = if selected {
            p.select
        } else if nodes {
            head_color(s, ia)
        } else if next {
            p.next
        } else if hovered {
            mix(p.select, p.wire, 0.6)
        } else {
            p.wire
        };
        if p.theme == Theme::Sketch {
            // Drawn by hand, they stop a little short of the cards.
            for (k, side, gap) in [(0, sa, 5.0), (3, sb, 7.0)] {
                let (nx, ny) = side.normal();
                w[k] = (w[k].0 + nx * gap * z, w[k].1 + ny * gap * z);
            }
        }
        if nodes {
            g.curve(&w, c, 1.0, width, false);
            continue;
        }
        let size = match p.theme {
            Theme::Studio => (7.0 * z).clamp(4.0, 9.0),
            _ => (9.0 * z).clamp(5.0, 12.0),
        };
        // The arrow's tip ends at the card's edge, rather than its middle line.
        let (nx, ny) = sb.normal();
        w[3] = (w[3].0 + nx * width / 2.0, w[3].1 + ny * width / 2.0);
        g.curve(&w, c, 1.0, width, false);
        arrow(g, w[3], sb, size, width, c);
    }
}

/// Node studio's ports where wires are plugged in: a ring where one leaves, filled where
/// it comes in.
fn paint_plugs(g: &Gfx, s: &SpaceScene) {
    let (p, z) = (&s.pal, s.cam.zoom);
    let rad = (6.0 * z).max(2.5);
    for (w, ia, ib, ..) in wires(s) {
        for (at, i, filled) in [(w[0], ia, false), (w[3], ib, true)] {
            let c = head_color(s, i);
            let back = if filled { head_color(s, ia) } else { p.canvas };
            g.fill_circle(at, rad, back, 1.0);
            g.stroke_circle(
                at,
                rad,
                if filled { p.canvas } else { c },
                1.0,
                (3.0 * z).max(1.3),
            );
            if filled {
                g.stroke_circle(at, rad + (1.5 * z).max(0.7), c, 1.0, (1.5 * z).max(0.7));
            }
        }
    }
}

fn paint_wiring(g: &Gfx, s: &SpaceScene) {
    let Some((from, side, x, y)) = s.wiring else {
        return;
    };
    let Some(r) = s.doc.items.get(from).and_then(space::rect) else {
        return;
    };
    let sr = s.cam.screen_rect(&r);
    let w = space::wire(space::port(&sr, side), side, (x, y), None, s.cam.zoom);
    g.curve(&w, s.pal.select, 1.0, 2.0, true);
    g.fill_circle((x, y), 5.0, s.pal.select, 1.0);
}

/// The little picture of a card's kind, `k` across, its top left at `x`, `y`.
pub fn kind_icon(g: &Gfx, kind: CardKind, (x, y): Pt, k: f64, c: Rgb, a: f64) {
    let w = (k * 0.12).max(1.0);
    let at = |px: f64, py: f64| (x + k * px, y + k * py);
    match kind {
        CardKind::Title => {
            // A "T" in a rounded square.
            g.stroke_round(&Rect::new(x, y, k, k), k * 0.22, c, a, w);
            g.lines(&[at(0.28, 0.32), at(0.72, 0.32)], c, a, w);
            g.lines(&[at(0.5, 0.32), at(0.5, 0.74)], c, a, w);
        }
        CardKind::Image => {
            // A framed picture: a hill and the sun.
            g.stroke_round(&Rect::new(x, y, k, k), k * 0.2, c, a, w);
            let hill = [
                at(0.12, 0.85),
                at(0.42, 0.5),
                at(0.62, 0.7),
                at(0.74, 0.58),
                at(0.9, 0.85),
            ];
            g.polygon(&hill, c, a);
            g.fill_circle(at(0.68, 0.3), k * 0.1, c, a);
        }
        CardKind::Description => {
            // Lines of text.
            for (py, len) in [(0.2, 1.0), (0.5, 0.8), (0.8, 0.55)] {
                g.lines(&[at(0.05, py), at(len, py)], c, a, w);
            }
        }
    }
}

/// A padlock, `size` tall, its top left at `x`, `y`.
fn lock_icon(g: &Gfx, (x, y): Pt, size: f64, c: Rgb, a: f64) {
    let w = size * 0.8;
    let body = Rect::new(x, y + size * 0.42, w, size * 0.58);
    g.fill_round(&body, size * 0.12, c, a);
    let (cx, cy, rad) = (x + w / 2.0, y + size * 0.42, w * 0.3);
    let arc: Vec<Pt> = (0..=12)
        .map(|k| std::f64::consts::PI * (1.0 + k as f64 / 12.0))
        .map(|t| (cx + rad * t.cos(), cy + rad * t.sin()))
        .collect();
    g.lines(&arc, c, a, (size * 0.13).max(1.0));
}

/// A little bar showing how much is done. Its left end is at `x`, `y` (its middle).
fn paint_bar(g: &Gfx, p: &Palette, (x, y): Pt, w: f64, z: f64, part: f64) {
    let part = part.clamp(0.0, 1.0);
    let c = if part >= 1.0 { p.done } else { p.accent };
    if p.theme == Theme::Bold {
        let r = Rect::new(x, y - 6.0 * z, w, 12.0 * z);
        g.fill_rect(&r, p.card, 1.0);
        g.fill_rect(&Rect::new(r.x, r.y, r.w * part, r.h), c, 1.0);
        g.stroke_round(&r, 0.0, p.fg, 1.0, (2.5 * z).max(1.0));
        return;
    }
    let h = (4.0 * z).max(1.5);
    let track = Rect::new(x, y - h / 2.0, w, h);
    g.fill_round(&track, h / 2.0, p.fg, 0.16);
    if part > 0.0 {
        let r = Rect::new(x, track.y, (w * part).max(h), h);
        g.fill_round(&r, h / 2.0, c, 1.0);
    }
}

fn tick(g: &Gfx, at: Pt, k: f64, c: Rgb, w: f64) {
    let p = [(-0.5, 0.02), (-0.12, 0.38), (0.55, -0.38)].map(|(x, y)| (at.0 + k * x, at.1 + k * y));
    g.lines(&p, c, 1.0, w);
}

/// The strip above the card: how far along a heading's steps are, or that a card is up
/// next or done; then what kind it is, on the card in play (a picture's name always shows).
fn paint_label(g: &Gfx, s: &SpaceScene, i: usize, r: &Rect, on: bool, hovered: bool) {
    let z = s.cam.zoom;
    let it = &s.doc.items[i];
    let p = &s.pal;
    let Some(l) = space::label_rect(r, z) else {
        return;
    };
    // In Node studio all of this is on the card itself.
    if p.theme == Theme::Nodes {
        return;
    }
    let prog = &s.plan.cards[i];
    let bold = p.theme == Theme::Bold;
    let size = if bold { 13.0 } else { 12.5 } * z;
    let mid = l.y + l.h / 2.0 - 1.0 * z;
    let mut x = l.x + 1.0 * z;
    let write = |t: &str, x: f64, c: Rgb| {
        let t = label(t, size, bold, None);
        t.paint(g, (x, mid - t.h / 2.0), c, 1.0);
        t.w
    };
    if prog.section.1 > 0 {
        let (done, all) = prog.section;
        let w = 52.0 * z;
        paint_bar(g, p, (x, mid), w, z, done as f64 / all as f64);
        x += w + 9.0 * z;
        x += write(&format!("{done} of {all} done"), x, p.quiet) + 10.0 * z;
    } else if prog.next && s.show_next {
        match p.theme {
            Theme::Sketch => {
                // Scribbled beside it.
                let t = label("do this next", 15.0 * z, true, None);
                let at = (r.right() - t.w * 0.75, r.y - t.h - 4.0 * z);
                g.turned(-0.07, at, || t.paint(g, at, p.next, 1.0));
            }
            Theme::Bold => {
                // A tag stuck over the corner.
                let t = label("Up next", 13.0 * z, true, None);
                let (w, h) = (t.w + 24.0 * z, 27.0 * z);
                let tag = Rect::new(r.right() - w + 6.0 * z, r.y - 19.0 * z, w, h);
                let middle = (tag.x + w / 2.0, tag.y + h / 2.0);
                g.turned(0.045, middle, || {
                    g.fill_rect(&tag, p.next, 1.0);
                    g.stroke_round(&tag, 0.0, p.fg, 1.0, (2.5 * z).max(1.0));
                    t.paint(
                        g,
                        (tag.x + 12.0 * z, middle.1 - t.h / 2.0),
                        p.on_accent,
                        1.0,
                    );
                });
            }
            _ => x += write("Up next", x, p.next) + 9.0 * z,
        }
    } else if prog.done && p.theme == Theme::Studio {
        tick(g, (x + 5.0 * z, mid), 9.0 * z, p.done, (1.6 * z).max(1.0));
        x += 15.0 * z;
        x += write("Done", x, p.done) + 9.0 * z;
    }
    let picture = it.kind == CardKind::Image;
    if (on || hovered || picture) && prog.section.1 == 0 {
        let icon = 11.0 * z;
        let c = if on { p.select } else { p.quiet };
        kind_icon(g, it.kind, (x, mid - icon / 2.0), icon, c, 1.0);
        x += icon + 6.0 * z;
        // A picture is labelled with its title, when it has one.
        let name: String = it.title.trim().chars().take(40).collect();
        let t = if picture && !name.is_empty() {
            &name
        } else {
            it.kind.label()
        };
        x += write(t, x, c) + 7.0 * z;
    }
    if it.locked {
        lock_icon(g, (x, mid - 5.5 * z), 11.0 * z, p.quiet, 1.0);
    }
}

/// How many of a group's steps are done, of how many.
fn group_steps(s: &SpaceScene, gr: &Group) -> (usize, usize) {
    let mut n = (0, 0);
    for (it, c) in s.doc.items.iter().zip(&s.plan.cards) {
        if it.group.as_deref() == Some(gr.id.as_str()) && c.step {
            n.0 += c.done as usize;
            n.1 += 1;
        }
    }
    n
}

/// A group: a frame around its cards with its name and how many of its steps are done,
/// or one small card when it's folded.
fn paint_group(g: &Gfx, s: &SpaceScene, gr: &Group) {
    let Some(r) = space::group_rect(s.doc, &gr.id).map(|r| s.cam.screen_rect(&r)) else {
        return;
    };
    if r.right() < 0.0 || r.x > s.width || r.bottom() < 0.0 || r.y > s.height {
        return;
    }
    let (p, z) = (&s.pal, s.cam.zoom);
    let color = gr.color.as_deref().map(|c| p.color(c));
    let index = s.doc.groups.iter().position(|x| x.id == gr.id);
    let (hovered, hot) = match s.hover {
        Hit::Group(i, hot) if Some(*i) == index && !s.still => (true, *hot),
        _ => (false, false),
    };
    let selected = !s.still && s.doc.members(&gr.id).all(|i| s.picked.contains(&i.id));
    let rad = match (p.theme, gr.folded) {
        (Theme::Studio, false) => 22.0,
        (Theme::Nodes, false) => 14.0,
        _ => p.theme.card_radius(),
    } * z;
    let tint = match (color, gr.folded) {
        (Some(c), true) => mix(c, p.card, if p.dark { 0.25 } else { 1.0 }),
        (None, true) => p.card,
        (Some(c), false) => c,
        (None, false) => p.fg,
    };
    let strength = match (p.theme, color.is_some(), gr.folded) {
        (_, _, true) => 1.0,
        (Theme::Bold, true, _) => 0.75,
        (Theme::Bold, false, _) => 0.0,
        (Theme::Sketch, true, _) => 0.4,
        (_, true, _) => 0.12,
        (_, false, _) => 0.035,
    };
    match p.theme {
        Theme::Sketch => {
            let edge = drawn(&r, z, &gr.id);
            g.polygon(&edge, tint, strength);
            let w = if gr.folded { 2.6 } else { 1.8 } * z;
            g.outline(&edge, p.fg, if gr.folded { 1.0 } else { 0.55 }, w.max(1.0));
        }
        Theme::Bold => {
            if gr.folded {
                hard_shadow(g, p, &r, z);
                g.fill_rect(&r, tint, 1.0);
            } else if strength > 0.0 {
                g.fill_rect(&r, tint, strength);
            } else {
                g.fill_rect(&r, p.card, 0.45);
            }
            let w = (3.0 * z).max(1.2);
            g.stroke_round(&r.grow(-w / 2.0), 0.0, p.fg, 1.0, w);
        }
        _ => {
            g.fill_round(&r, rad, tint, strength);
            let a = if color.is_some() { 0.45 } else { 0.13 } * if hovered { 1.8 } else { 1.0 };
            g.stroke_round(&r.grow(-0.5), rad, color.unwrap_or(p.fg), a, 1.0);
        }
    }
    if selected {
        paint_selected(g, p, &r, rad);
    }

    // The fold button: an arrow pointing down when open, across when folded.
    let (cx, cy) = space::fold_spot(&r, gr.folded, z);
    if hot {
        let b = Rect::new(cx - 12.0 * z, cy - 12.0 * z, 24.0 * z, 24.0 * z);
        g.fill_round(&b, p.btn_radius.min(6.0) * z, p.fg, 0.12);
    }
    let k = 4.0 * z;
    let arrow = if gr.folded {
        [
            (cx - k / 2.0, cy - k),
            (cx + k / 2.0, cy),
            (cx - k / 2.0, cy + k),
        ]
    } else {
        [
            (cx - k, cy - k / 2.0),
            (cx, cy + k / 2.0),
            (cx + k, cy - k / 2.0),
        ]
    };
    let w = if p.dark { 1.5 } else { 2.2 };
    g.lines(&arrow, p.fg, 0.85, (w * z).max(1.0));

    // Its name, readable from further out than the cards are.
    let (done, steps) = group_steps(s, gr);
    let x = r.x + 42.0 * z;
    let right = r.right() - 16.0 * z;
    let mut name_right = right;
    if steps > 0 {
        let t = label(
            &format!("{done} of {steps} done"),
            (12.5 * z).max(9.0),
            false,
            None,
        );
        if x + t.w + 60.0 * z < right {
            t.paint(g, (right - t.w, cy - t.h / 2.0), p.quiet, 1.0);
            name_right = right - t.w - 12.0 * z;
        }
        if gr.folded {
            let at = (r.x + 16.0 * z, r.bottom() - 11.0 * z);
            let part = done as f64 / steps as f64;
            paint_bar(g, p, at, r.w - 32.0 * z, z * 0.8, part);
        }
    }
    let name = match gr.name.trim() {
        "" => "Group",
        n => n,
    };
    let t = label(
        name,
        (14.5 * z).max(10.0),
        true,
        Some((name_right - x).max(10.0)),
    );
    t.paint(g, (x, cy - t.h / 2.0), p.fg, 1.0);
}

/// A number that's always the same for `id`, for what looks done by hand.
fn seed(id: &str) -> u64 {
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}

/// How a sticky note hangs (radians).
fn tilt(id: &str) -> f64 {
    let n = seed(id) % 7;
    (n as f64 - 3.0) * 0.0062 + if n >= 3 { 0.004 } else { -0.004 }
}

/// A rectangle drawn by hand: its sides bend a little, and its corners don't quite meet
/// where they should.
fn drawn(r: &Rect, z: f64, id: &str) -> Vec<Pt> {
    let mut rng = fastrand::Rng::with_seed(seed(id));
    let mut off = |by: f64| (rng.f64() - 0.5) * 2.0 * by * z;
    let corners = [
        (r.x + off(2.5), r.y + off(2.0)),
        (r.right() + off(2.5), r.y + off(2.0)),
        (r.right() + off(2.5), r.bottom() + off(2.0)),
        (r.x + off(2.5), r.bottom() + off(2.0)),
    ];
    let mut out = vec![];
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let (bend, lean) = (off(2.2), off(1.2));
        for n in 0..10 {
            let t = n as f64 / 10.0;
            let side =
                bend * (std::f64::consts::PI * t).sin() + lean * (std::f64::consts::TAU * t).sin();
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            out.push(if k % 2 == 0 {
                (x, y + side)
            } else {
                (x + side, y)
            });
        }
    }
    out
}

fn hard_shadow(g: &Gfx, p: &Palette, r: &Rect, z: f64) {
    let d = 6.0 * z;
    g.fill_rect(&Rect::new(r.x + d, r.y + d, r.w, r.h), p.fg, 1.0);
}

/// The line around what's selected.
fn paint_selected(g: &Gfx, p: &Palette, r: &Rect, rad: f64) {
    let (off, w) = match p.theme {
        Theme::Bold => (4.0, 3.0),
        Theme::Sketch => (4.0, 2.0),
        _ => (1.5, 2.0),
    };
    g.stroke_round(&r.grow(off), rad + off, p.select, 1.0, w);
}

/// The done checkbox: filled and ticked when done, a ring (or a box) otherwise.
fn paint_check(g: &Gfx, s: &SpaceScene, it: &Item, r: &Rect, f: &Face, hot: bool) {
    let (z, p) = (s.cam.zoom, &s.pal);
    let at = space::check_spot(r, it, z);
    let rad = space::CHECK_R * z;
    let done = it.is_done();
    match f.shape {
        // A big tick, over the edge of the note.
        Shape::Note | Shape::Drawn => {
            if done {
                let at = (at.0 + 3.0 * z, at.1 - 3.0 * z);
                tick(g, at, 21.0 * z, p.done, (5.0 * z).max(1.6));
            } else {
                let c = if hot { p.done } else { p.fg };
                let b = Rect::new(at.0 - rad, at.1 - rad, 2.0 * rad, 2.0 * rad);
                g.outline(&drawn(&b, z * 0.6, &it.id), c, 1.0, (1.8 * z).max(1.0));
            }
        }
        Shape::Block => {
            let b = Rect::new(at.0 - rad, at.1 - rad, 2.0 * rad, 2.0 * rad);
            g.fill_rect(&b, if hot && !done { p.done } else { p.card }, 1.0);
            g.stroke_round(&b, 0.0, f.edge, 1.0, (2.5 * z).max(1.0));
            if done {
                tick(g, at, 13.0 * z, p.fg, (3.0 * z).max(1.2));
            }
        }
        _ => {
            // On Node studio's headers it's dark, like the title.
            let node = matches!(f.shape, Shape::Node(_));
            let dark = (0.09, 0.094, 0.11);
            if done {
                let (c, mark) = match f.shape {
                    Shape::Node(head) => (dark, head),
                    _ => (p.done, dark),
                };
                g.fill_circle(at, rad, c, 1.0);
                tick(g, at, 9.5 * z, mark, (1.8 * z).max(1.1));
            } else {
                let c = match (node, hot) {
                    (true, _) => dark,
                    (_, true) => p.done,
                    _ => f.ink,
                };
                if hot {
                    g.fill_circle(at, rad, c, 0.2);
                }
                let a = if node || hot { 1.0 } else { 0.5 };
                g.stroke_circle(at, rad - 0.5, c, a, (1.4 * z).max(1.0));
            }
        }
    }
}

/// A selected card's colour.
pub fn picked_fill(p: &Palette, it: &Item, f: &Face) -> Rgb {
    let solid = it.kind == CardKind::Title && it.color.is_none();
    if f.shape == Shape::Round && !solid {
        mix(p.select, f.fill, 0.1)
    } else {
        f.fill
    }
}

/// What a card's text is on.
fn paint_back(g: &Gfx, s: &SpaceScene, it: &Item, r: &Rect, f: &Face, on: bool, hovered: bool) {
    let (p, z) = (&s.pal, s.cam.zoom);
    let rad = p.theme.card_radius() * z;
    let picture = it.kind == CardKind::Image;
    match f.shape {
        Shape::Round => {
            let own = it.color.is_some();
            let solid = it.kind == CardKind::Title && !own;
            let fill = if on { picked_fill(p, it, f) } else { f.fill };
            g.fill_round(r, rad, fill, 1.0);
            if picture {
                paint_image(g, s, it, r, rad);
            }
            let edge = if on && !solid {
                p.select
            } else if hovered {
                mix(p.fg, f.edge, 0.3)
            } else {
                f.edge
            };
            let w = if on || (picture && own) { 1.5 } else { 1.0 };
            g.stroke_round(&r.grow(-w / 2.0), rad, edge, 1.0, w);
            if on && solid {
                paint_selected(g, p, &r.grow(1.0), rad);
            }
            return;
        }
        Shape::Node(head) => {
            if z > 0.35 {
                g.shadow(r, rad, 9.0 * z, true);
            }
            g.fill_round(r, rad, f.fill, 1.0);
            let (lines, _) = space::shown_lines(it);
            let h = space::head_h(it, lines) * z;
            if picture {
                let rest = Rect::new(r.x, r.y + h, r.w, r.h - h);
                // Its corners at the top are square, under the header.
                let whole = Rect::new(rest.x, rest.y - rad, rest.w, rest.h + rad);
                g.clip(&rest, || paint_image(g, s, it, &whole, rad));
            }
            let bar = Rect::new(r.x, r.y, r.w, h);
            let longer = Rect::new(r.x, r.y, r.w, h + rad);
            g.clip(&bar, || g.fill_round(&longer, rad, head, 1.0));
            if hovered && !on {
                g.stroke_round(&r.grow(-0.5), rad, p.fg, 0.35, 1.0);
            }
        }
        Shape::Note => {
            if z > 0.35 {
                let under = Rect::new(r.x + 2.0 * z, r.y + 5.0 * z, r.w - 4.0 * z, r.h - 3.0 * z);
                g.shadow(&under, rad, 9.0 * z, false);
                g.shadow(&under, rad, 5.0 * z, false);
            }
            g.fill_round(r, rad, f.fill, 1.0);
            if hovered && !on {
                g.stroke_round(&r.grow(-0.5), rad, p.fg, 0.3, 1.0);
            }
        }
        Shape::Drawn if picture => {
            // A photo print.
            if z > 0.35 {
                g.shadow(r, rad, 10.0 * z, false);
                g.shadow(r, rad, 5.0 * z, false);
            }
            g.fill_rect(r, f.fill, 1.0);
            paint_image(g, s, it, &r.grow(-7.0 * z), 0.0);
            g.stroke_round(
                &r.grow(-0.5),
                rad,
                p.fg,
                if hovered { 0.5 } else { 0.18 },
                1.0,
            );
        }
        Shape::Drawn => {
            let edge = drawn(r, z, &it.id);
            g.polygon(&edge, f.fill, 1.0);
            let w = if hovered { 3.4 } else { 2.8 };
            g.outline(&edge, f.edge, 1.0, (w * z).max(1.1));
        }
        Shape::Block => {
            hard_shadow(g, p, r, z);
            g.fill_rect(r, f.fill, 1.0);
            if picture {
                paint_image(g, s, it, r, 0.0);
            }
            let w = (if hovered { 4.0 } else { 3.0 } * z).max(1.2);
            g.stroke_round(&r.grow(-w / 2.0), 0.0, f.edge, 1.0, w);
        }
    }
    if on {
        paint_selected(g, p, r, rad);
    }
}

/// What's on a card in Node studio besides its text: its kind, on the header, and a line
/// saying how it's going.
fn paint_node_info(g: &Gfx, s: &SpaceScene, i: usize, r: &Rect) {
    let (p, z) = (&s.pal, s.cam.zoom);
    let (it, at) = (&s.doc.items[i], &s.plan.cards[i]);
    let dark = (0.09, 0.094, 0.11);
    let rtl = space::rtl(it);
    let (lines, _) = space::shown_lines(it);
    // On one line with the title, where that leaves room.
    let mid = r.y + space::check_spot(&Rect::new(0.0, 0.0, 0.0, 0.0), it, 1.0).1 * z;
    let pad = space::PAD * z;
    let mut right = r.right() - pad;
    if at.tickable(it.kind) && !rtl {
        right -= (2.0 * space::CHECK_R + 8.0) * z;
    }
    if it.locked && !rtl {
        right -= 9.0 * z;
        lock_icon(g, (right, mid - 6.0 * z), 11.0 * z, dark, 0.85);
        right -= 7.0 * z;
    }
    let small = 12.5 * z;
    let named = it.kind != CardKind::Title;
    if named {
        let kind = match it.kind {
            CardKind::Image => "Picture",
            _ if at.step => "Step",
            _ => "Note",
        };
        let t = label(kind, small, false, None);
        let (style, name) = match it.kind {
            CardKind::Image if it.title.trim().is_empty() => (Style::Head, "Picture"),
            _ => (Style::Head, it.title.as_str()),
        };
        let room = (right - r.x - pad) / z;
        if it.kind == CardKind::Image {
            // (A step's title is painted with its text.)
            let n = label(name, style.size() * z, true, Some((room * z).max(1.0)));
            n.paint(g, (r.x + pad, mid - n.h / 2.0), dark, 1.0);
        }
        let used = label(name, style.size() * z, true, None).w;
        if !rtl && lines <= 1 && used + t.w + 24.0 * z < room * z && name != kind {
            t.paint(g, (right - t.w, mid - t.h / 2.0), dark, 0.8);
        }
    } else {
        let t = label("Title", small, true, None);
        t.paint(g, (r.x + pad, mid - t.h / 2.0), dark, 1.0);
    }
    if it.kind == CardKind::Image {
        return;
    }
    let row = Rect::new(
        r.x + space::ROW_MARGIN * z,
        r.bottom() - (space::ROW_H + space::ROW_MARGIN) * z,
        r.w - 2.0 * space::ROW_MARGIN * z,
        space::ROW_H * z,
    );
    g.fill_round(&row, 5.0 * z, p.canvas, 1.0);
    let waits = it
        .after
        .iter()
        .filter_map(|a| s.doc.item_index(a))
        .filter(|a| !s.plan.cards[*a].done)
        .count();
    let (what, value) = match at {
        _ if at.section.1 > 0 => ("Progress", format!("{} of {}", at.section.0, at.section.1)),
        _ if at.done => ("Status", "Done".into()),
        _ if at.next && s.show_next => ("Status", "Up next".into()),
        _ if waits > 0 && !at.next => (
            "Waits for",
            format!("{waits} step{}", if waits == 1 { "" } else { "s" }),
        ),
        _ => ("Status", "To do".into()),
    };
    let mid = row.mid_y();
    let t = label(what, small, false, None);
    t.paint(g, (row.x + 10.0 * z, mid - t.h / 2.0), p.quiet, 1.0);
    let c = match value.as_str() {
        "Done" => p.done,
        "Up next" => p.next,
        _ => p.fg,
    };
    let t = label(&value, small, true, None);
    t.paint(g, (row.right() - 10.0 * z - t.w, mid - t.h / 2.0), c, 1.0);
}

fn paint_card(g: &Gfx, s: &SpaceScene, i: usize) {
    let it = &s.doc.items[i];
    let Some(wr) = space::rect(it) else { return };
    let r = s.cam.screen_rect(&wr);
    let z = s.cam.zoom;
    if r.right() < -40.0
        || r.x > s.width + 40.0
        || r.bottom() < -40.0
        || r.y - space::LABEL_H * z > s.height + 40.0
    {
        return;
    }
    let p = s.pal;
    let selected = !s.still && s.picked.contains(&it.id);
    let hovered = !s.still && matches!(s.hover, Hit::Card(h, _) if *h == i);
    let wiring_from = s.wiring.is_some_and(|(f, ..)| f == i);
    let wiring_target = s.wiring.is_some_and(|(f, ..)| f != i) && hovered;
    let prog: &Progress = &s.plan.cards[i];
    let f = face(&p, it, prog);
    let typing = s.editing.filter(|e| e.0 == it.id).map(|e| e.1);
    let editing = typing.is_some();

    // Notes and photos hang askew, until they're picked up.
    let loose = f.shape == Shape::Note || (f.shape == Shape::Drawn && it.kind == CardKind::Image);
    let angle = if loose && !selected && !editing && !wiring_from && !wiring_target {
        tilt(&it.id)
    } else {
        0.0
    };
    g.turned(angle, (r.x + r.w / 2.0, r.mid_y()), || {
        paint_back(g, s, it, &r, &f, selected || wiring_target, hovered);
        if p.theme == Theme::Nodes {
            paint_node_info(g, s, i, &r);
        }
        if it.kind != CardKind::Image {
            paint_text(g, s, it, &r, &f, prog, typing);
            // The checkbox: there once done, or when the card can be done or is in play.
            let on_check = matches!(s.hover, Hit::Card(h, Part::Check) if *h == i);
            let in_play = (prog.next && s.show_next) || hovered || selected;
            let boxed = prog.tickable(it.kind) && (it.is_done() || (!s.still && in_play));
            if boxed {
                paint_check(g, s, it, &r, &f, on_check);
            }
        }
    });
    if !s.still && !it.hide_label {
        paint_label(g, s, i, &r, selected, hovered);
    }

    // Resize handles on the one selected card: dots at its corners, and the edge under
    // the pointer lit up.
    let rad = p.theme.card_radius() * z;
    let resizable = !s.still && !editing && !it.locked && s.wiring.is_none();
    if resizable && selected && s.picked.len() == 1 {
        let hot = match s.hover {
            Hit::Card(h, Part::Resize(hd)) if *h == i => Some(*hd),
            _ => None,
        };
        if let Some(h) = hot.filter(|h| !space::Handle::CORNERS.contains(h)) {
            let (a, b) = match h {
                space::Handle::N => ((r.x + rad, r.y), (r.right() - rad, r.y)),
                space::Handle::S => ((r.x + rad, r.bottom()), (r.right() - rad, r.bottom())),
                space::Handle::W => ((r.x, r.y + rad), (r.x, r.bottom() - rad)),
                _ => ((r.right(), r.y + rad), (r.right(), r.bottom() - rad)),
            };
            g.lines(&[a, b], p.select, 1.0, 4.0);
        }
        for h in space::Handle::CORNERS {
            let at = h.point(&r.grow(1.0));
            let k = if hot == Some(h) { 6.0 } else { 5.0 };
            let fill = if hot == Some(h) { p.select } else { p.canvas };
            if p.theme == Theme::Bold {
                let b = Rect::new(at.0 - k, at.1 - k, 2.0 * k, 2.0 * k);
                g.fill_rect(&b, if hot == Some(h) { p.select } else { p.card }, 1.0);
                g.stroke_round(&b, 0.0, p.select, 1.0, 2.5);
            } else {
                g.fill_circle(at, k, fill, 1.0);
                g.stroke_circle(at, k, p.select, 1.0, 1.5);
            }
        }
    }

    // Ports: shown on the card under the pointer, the selected one, and while wiring.
    if s.still || editing || !(hovered || selected || wiring_from) {
        return;
    }
    let rr = (space::PORT_R * z).max(4.0);
    let ring = match f.shape {
        Shape::Node(head) => head,
        _ if p.theme == Theme::Studio => p.select,
        _ => p.fg,
    };
    for side in Side::ALL {
        let pt = space::port(&r, side);
        let hot = matches!(s.hover, Hit::Card(h, Part::Port(sd)) if *h == i && *sd == side)
            || s.wiring.is_some_and(|(f, sd, ..)| f == i && sd == side);
        if hot {
            // A "+" to add (or wire up) the card that comes next.
            let rad = (rr * 1.7).max(9.0);
            g.fill_circle(pt, rad, p.accent, 1.0);
            if p.theme == Theme::Bold {
                g.stroke_circle(pt, rad, p.fg, 1.0, 2.5);
            }
            let k = rad * 0.42;
            let w = if p.theme == Theme::Bold { 2.6 } else { 1.7 };
            g.lines(&[(pt.0 - k, pt.1), (pt.0 + k, pt.1)], p.on_accent, 1.0, w);
            g.lines(&[(pt.0, pt.1 - k), (pt.0, pt.1 + k)], p.on_accent, 1.0, w);
        } else {
            g.fill_circle(pt, rr, p.canvas, 1.0);
            g.stroke_circle(pt, rr, ring, 1.0, (2.2 * z).clamp(1.5, 3.0));
        }
    }
}

/// A card's title, and the text under it, except for the one being typed.
fn paint_text(
    g: &Gfx,
    s: &SpaceScene,
    it: &Item,
    r: &Rect,
    f: &Face,
    prog: &Progress,
    typing: Option<bool>,
) {
    let z = s.cam.zoom;
    let pad = space::PAD * z;
    let (tl, bl) = space::shown_lines(it);
    // The checkbox is at the far end of the title, so text written right to left starts
    // after it.
    let tx = if space::rtl(it) {
        r.x + pad + space::CHECK_ROOM * z
    } else {
        r.x + pad
    };
    let (style, blank) = match it.kind {
        CardKind::Title => (Style::Title, "Title"),
        _ => (Style::Head, "Untitled"),
    };
    let empty = it.title.trim().is_empty();
    // What's finished steps back, where its colour doesn't say so already.
    let faded = prog.done && prog.section.1 == 0 && f.shape == Shape::Round;
    if typing != Some(false) {
        words::paint(
            g,
            style,
            if empty { blank } else { &it.title },
            (tx, r.y + space::title_top(it) * z),
            space::title_w(it),
            z,
            tl,
            (
                f.ink,
                if empty {
                    0.5
                } else if faded {
                    0.7
                } else {
                    1.0
                },
            ),
        );
    }
    if bl > 0 && typing != Some(true) {
        words::paint(
            g,
            Style::Body,
            space::body(it),
            (r.x + pad, r.y + space::body_top(it, tl) * z),
            space::card_w(it) - 2.0 * space::PAD,
            z,
            bl,
            (f.body, if faded { 0.75 } else { 1.0 }),
        );
    }
}

/// An image card's picture, filling `r` (cropped to its shape if need be).
fn paint_image(g: &Gfx, s: &SpaceScene, it: &Item, r: &Rect, rad: f64) {
    if it.image.as_deref().is_some_and(|n| g.picture(n, r, rad)) {
        return;
    }
    let t = label(
        "Picture not found",
        12.0 * s.cam.zoom.max(0.6),
        false,
        Some((r.w - 8.0).max(1.0)),
    );
    let at = (r.x + (r.w - t.w) / 2.0, r.mid_y() - t.h / 2.0);
    t.paint(g, at, s.pal.quiet, 1.0);
}

/// The size of a card being resized, in a pill under it, saying when its height
/// follows its text (or its picture's shape).
fn paint_size(g: &Gfx, s: &SpaceScene, r: &Rect, (w, h): Pt, auto: Option<&str>) {
    let size = match auto {
        Some(what) => format!("{w:.0} × {h:.0} · {what}"),
        None => format!("{w:.0} × {h:.0}"),
    };
    let t = label(&size, 12.0, true, None);
    let pill = Rect::new(
        r.x + r.w / 2.0 - t.w / 2.0 - 9.0,
        r.bottom() + 12.0,
        t.w + 18.0,
        t.h + 8.0,
    );
    let p = &s.pal;
    g.fill_round(&pill, p.btn_radius.min(6.0), p.accent, 1.0);
    t.paint(g, (pill.x + 9.0, pill.y + 4.0), p.on_accent, 1.0);
}

fn paint_minimap(g: &Gfx, s: &SpaceScene) {
    let Some(m) = space::minimap(s.doc, s.cam, s.width, s.height, s.map_held) else {
        return;
    };
    let p = s.pal;
    float_shadow(g, &p, &m.panel);
    g.fill_round(&m.panel, p.radius, p.panel, 1.0);
    let w = p.edge_w;
    g.stroke_round(&m.panel.grow(-w / 2.0), p.radius, p.panel_edge, 1.0, w);
    g.clip(&m.panel.grow(-p.edge_w), || {
        for gr in &s.doc.groups {
            let Some(r) = space::group_rect(s.doc, &gr.id) else {
                continue;
            };
            let (x, y) = m.to_map(r.x, r.y);
            let c = gr.color.as_deref().map_or(p.fg, |c| p.color(c));
            let r = Rect::new(x, y, r.w * m.scale, r.h * m.scale);
            g.fill_round(&r, 2.0, c, if gr.folded { 0.6 } else { 0.16 });
        }
        for it in s.doc.items.iter().filter(|it| !s.doc.is_folded(it)) {
            let Some(r) = space::rect(it) else { continue };
            let (x, y) = m.to_map(r.x, r.y);
            let (c, a) = match &it.color {
                _ if s.picked.contains(&it.id) => (p.select, 1.0),
                Some(c) => (p.color(c), 1.0),
                None => (p.fg, 0.38),
            };
            let r = Rect::new(x, y, (r.w * m.scale).max(2.0), (r.h * m.scale).max(2.0));
            g.fill_round(&r, 1.5, c, a);
        }
        let (x0, y0) = m.to_map(s.cam.x, s.cam.y);
        let (wx1, wy1) = s.cam.world(s.width, s.height);
        let (x1, y1) = m.to_map(wx1, wy1);
        let view = Rect::new(x0, y0, x1 - x0, y1 - y0);
        g.fill_round(&view, 3.0, p.select, 0.1);
        g.stroke_round(&view, 3.0, p.select, 0.95, 1.5);
    });
}
