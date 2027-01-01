//! The space: an endless canvas of cards connected by wires.
//!
//! This is its geometry, without drawing: the camera, how big cards are, their four
//! ports (top, right, bottom, left), which sides a wire uses, what is under the pointer,
//! tidying, and the minimap.
//!
//! A wire from card A to card B means B comes after A. It leaves A and enters B by the
//! sides facing each other: a card below is wired bottom to top, a card beside it right
//! to left.

use crate::gfx::Rect;
use crate::model::{CardKind, Item, Roadmap};
use crate::text::{self, Lines, Style};
use crate::theme::Theme;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::rc::Rc;

/// What's selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sel {
    #[default]
    None,
    Item(String),
    /// A connection: the card it leaves, and the one after it.
    Link(String, String),
}

pub const CARD_W: f64 = 300.0;
/// How narrow and wide a card can be made.
pub const MIN_W: f64 = 216.0;
/// Image cards can be smaller.
pub const MIN_IMAGE_W: f64 = 96.0;
/// The shape of an image card whose picture's shape isn't known.
pub const IMAGE_ASPECT: f64 = 0.75;
pub const MAX_W: f64 = 720.0;
/// Room kept right of a card's title for its done checkbox.
pub const CHECK_ROOM: f64 = 28.0;
pub const CHECK_R: f64 = 9.0;
/// The strip above a card with its kind written in; it's a handle for moving it too.
pub const LABEL_H: f64 = 24.0;
/// Below this zoom the label isn't shown.
pub const LABEL_ZOOM: f64 = 0.45;
pub const PAD: f64 = 18.0;
/// Node studio's card headers, the room above and under a title in one, and the line at
/// the bottom of its cards.
pub const HEAD_H: f64 = 28.0;
pub const HEAD_PAD: f64 = 8.0;
pub const ROW_H: f64 = 22.0;
pub const ROW_MARGIN: f64 = 9.0;
/// Between a description card's title and its text.
pub const BODY_GAP: f64 = 6.0;
/// A card fitting its text shows at most this many lines of it; one made taller shows
/// more.
pub const MAX_BODY_LINES: usize = 12;
pub const MAX_H: f64 = 1600.0;
/// How far from a selected card's edges its resize handles reach, on screen.
pub const HANDLE: f64 = 6.0;
pub const GAP_X: f64 = 56.0;
pub const GAP_Y: f64 = 96.0;
pub const PORT_R: f64 = 6.0;
/// Around a group's cards, and above them for its name (and their labels).
pub const GROUP_PAD: f64 = 24.0;
pub const GROUP_TOP: f64 = 64.0;
/// The strip at the top of a group that's its handle.
pub const GROUP_HEAD: f64 = 40.0;
/// A folded group.
pub const FOLD_W: f64 = 300.0;
pub const FOLD_H: f64 = 64.0;
pub const MIN_ZOOM: f64 = 0.12;
pub const MAX_ZOOM: f64 = 2.5;
pub const GRID: f64 = 24.0;
pub const MAP_W: f64 = 200.0;
pub const MAP_H: f64 = 130.0;
pub const MAP_MARGIN: f64 = 16.0;
/// Room under the minimap for the view controls.
pub const MAP_BOTTOM: f64 = 78.0;

/// What part of the space is on screen: `x`, `y` is the world point at the top left.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Camera {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            zoom: 0.9,
            x: -80.0,
            y: -80.0,
        }
    }
}

impl Camera {
    pub fn sx(&self, wx: f64) -> f64 {
        (wx - self.x) * self.zoom
    }
    pub fn sy(&self, wy: f64) -> f64 {
        (wy - self.y) * self.zoom
    }
    pub fn world(&self, sx: f64, sy: f64) -> (f64, f64) {
        (sx / self.zoom + self.x, sy / self.zoom + self.y)
    }
    pub fn screen_rect(&self, r: &Rect) -> Rect {
        Rect::new(self.sx(r.x), self.sy(r.y), r.w * self.zoom, r.h * self.zoom)
    }
    /// Zooms to `zoom`, keeping the world point under `sx`, `sy` where it is.
    pub fn zoom_at(&mut self, zoom: f64, sx: f64, sy: f64) {
        let (wx, wy) = self.world(sx, sy);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.x = wx - sx / self.zoom;
        self.y = wy - sy / self.zoom;
    }
    /// Puts world point `wx`, `wy` in the middle of a `w` × `h` view.
    pub fn centered_on(&self, wx: f64, wy: f64, w: f64, h: f64) -> Camera {
        Camera {
            zoom: self.zoom,
            x: wx - w / 2.0 / self.zoom,
            y: wy - h / 2.0 / self.zoom,
        }
    }
    /// Shows all of `bounds` in a `w` × `h` view, clear of the tools floating over it.
    pub fn fit(bounds: &Rect, w: f64, h: f64) -> Camera {
        let [left, top, right, bottom] = Theme::now().insets();
        // Cards have labels above them, so they need more room at the sides than that.
        let pad = if left + top + bottom > 0.0 {
            80.0
        } else {
            120.0
        };
        let (iw, ih) = (w - left - right, h - top - bottom);
        let zoom = ((iw - pad) / bounds.w)
            .min((ih - pad) / bounds.h)
            .clamp(MIN_ZOOM, 1.1);
        let c = Camera {
            zoom,
            x: 0.0,
            y: 0.0,
        };
        let mut c = c.centered_on(bounds.x + bounds.w / 2.0, bounds.mid_y(), iw, ih);
        c.x -= left / zoom;
        c.y -= top / zoom;
        c
    }
    /// Between `self` (t = 0) and `to` (t = 1), zooming evenly.
    pub fn lerp(&self, to: &Camera, t: f64, w: f64, h: f64) -> Camera {
        let (ax, ay) = self.world(w / 2.0, h / 2.0);
        let (bx, by) = to.world(w / 2.0, h / 2.0);
        let zoom = (self.zoom.ln() + (to.zoom.ln() - self.zoom.ln()) * t).exp();
        let c = Camera {
            zoom,
            x: 0.0,
            y: 0.0,
        };
        c.centered_on(ax + (bx - ax) * t, ay + (by - ay) * t, w, h)
    }
}

/// How wide a card is.
pub fn card_w(it: &Item) -> f64 {
    it.width.unwrap_or(CARD_W).clamp(min_w(it), MAX_W)
}

/// How narrow a card can be made.
pub fn min_w(it: &Item) -> f64 {
    if it.kind == CardKind::Image {
        MIN_IMAGE_W
    } else {
        MIN_W
    }
}

/// A card's title, wrapped.
fn title_text(it: &Item) -> Rc<Lines> {
    let style = match it.kind {
        CardKind::Title => Style::Title,
        _ => Style::Head,
    };
    text::lines(style, &it.title, title_w(it))
}

/// The room a card's title has across (at 100%).
pub fn title_w(it: &Item) -> f64 {
    card_w(it) - 2.0 * PAD - CHECK_ROOM
}

/// The text under a description card's title, as it's shown.
pub fn body(it: &Item) -> &str {
    it.notes.trim_end()
}

fn body_text(it: &Item) -> Rc<Lines> {
    text::lines(Style::Body, body(it), card_w(it) - 2.0 * PAD)
}

/// How tall the first `n` lines of a card's title are.
pub fn title_h(it: &Item, n: usize) -> f64 {
    title_text(it).height(n)
}

/// Lines of the title, and of the text under it (0 for title cards, or with no text).
pub fn text_lines(it: &Item) -> (usize, usize) {
    match it.kind {
        CardKind::Title => (title_text(it).count().clamp(1, 3), 0),
        CardKind::Description => (
            title_text(it).count().clamp(1, 2),
            if body(it).is_empty() {
                0
            } else {
                body_text(it).count()
            },
        ),
        CardKind::Image => (0, 0),
    }
}

/// How tall a card's coloured header is, holding `lines` of a step's title (0 in themes
/// that have none).
pub fn head_h(it: &Item, lines: usize) -> f64 {
    match (Theme::now(), it.kind) {
        (Theme::Nodes, CardKind::Description) => title_h(it, lines) + 2.0 * HEAD_PAD,
        (Theme::Nodes, _) => HEAD_H,
        _ => 0.0,
    }
}

/// Where a card's title starts, from its top.
pub fn title_top(it: &Item) -> f64 {
    match (Theme::now(), it.kind) {
        (Theme::Nodes, CardKind::Title) => HEAD_H + 7.0,
        (Theme::Nodes, _) => HEAD_PAD,
        _ => PAD,
    }
}

/// Where the text under `lines` of title starts, from the card's top.
pub fn body_top(it: &Item, lines: usize) -> f64 {
    match Theme::now() {
        Theme::Nodes => head_h(it, lines) + 9.0,
        _ => PAD + title_h(it, lines) + BODY_GAP,
    }
}

/// Room kept under a card's text; in Node studio a line saying how it's going is there.
fn foot(it: &Item) -> f64 {
    match (Theme::now(), it.kind) {
        (_, CardKind::Image) => 0.0,
        (Theme::Nodes, _) => 7.0 + ROW_H + ROW_MARGIN,
        _ => PAD,
    }
}

/// How tall a card is with `t` lines of title, and text under it this tall.
fn tall(it: &Item, t: usize, text: Option<f64>) -> f64 {
    let end = match text {
        Some(h) => body_top(it, t) + h,
        None if Theme::now() == Theme::Nodes && it.kind == CardKind::Description => head_h(it, t),
        None => title_top(it) + title_h(it, t),
    };
    (end + foot(it)).ceil()
}

/// The height that fits a card's text (up to `MAX_BODY_LINES` of it).
pub fn auto_h(it: &Item) -> f64 {
    if it.kind == CardKind::Image {
        // The picture's own shape.
        return head_h(it, 1) + card_w(it) * it.aspect.unwrap_or(IMAGE_ASPECT);
    }
    let (t, b) = text_lines(it);
    let text = (b > 0).then(|| body_text(it).height(b.min(MAX_BODY_LINES)));
    tall(it, t, text)
}

/// The least height a card can have: room for one line of its title.
pub fn min_h(it: &Item) -> f64 {
    match it.kind {
        CardKind::Image => 48.0 + head_h(it, 1),
        _ => tall(it, 1, None),
    }
}

/// A card's size: as wide as it's been made, as tall as it's been made or as its text.
pub fn size(it: &Item) -> (f64, f64) {
    let h = it
        .height
        .map_or_else(|| auto_h(it), |h| h.clamp(min_h(it), MAX_H));
    (card_w(it), h)
}

/// The lines of title and of text that fit in the card as it is.
pub fn shown_lines(it: &Item) -> (usize, usize) {
    if it.kind == CardKind::Image {
        return (0, 0);
    }
    let (t, b) = text_lines(it);
    if it.height.is_none() {
        return (t, b.min(MAX_BODY_LINES));
    }
    let h = size(it).1 - foot(it);
    let t = title_text(it).fitting(h - title_top(it)).clamp(1, t);
    if b == 0 {
        return (t, 0);
    }
    (t, body_text(it).fitting(h - body_top(it, t)).min(b))
}

/// Is the card written right to left? It's then laid out the other way round.
pub fn rtl(it: &Item) -> bool {
    text::rtl(&it.title) || (it.title.trim().is_empty() && text::rtl(&it.notes))
}

/// A corner or edge of a card, dragged to resize it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl Handle {
    pub const CORNERS: [Handle; 4] = [Handle::NW, Handle::NE, Handle::SE, Handle::SW];

    pub fn left(self) -> bool {
        matches!(self, Handle::W | Handle::NW | Handle::SW)
    }
    pub fn right(self) -> bool {
        matches!(self, Handle::E | Handle::NE | Handle::SE)
    }
    pub fn top(self) -> bool {
        matches!(self, Handle::N | Handle::NE | Handle::NW)
    }
    pub fn bottom(self) -> bool {
        matches!(self, Handle::S | Handle::SE | Handle::SW)
    }
    /// Changes the width, the height, or both.
    pub fn sideways(self) -> bool {
        self.left() || self.right()
    }
    pub fn upways(self) -> bool {
        self.top() || self.bottom()
    }
    /// Where it is on a card `r` (on screen).
    pub fn point(self, r: &Rect) -> (f64, f64) {
        let x = if self.left() {
            r.x
        } else if self.right() {
            r.right()
        } else {
            r.x + r.w / 2.0
        };
        let y = if self.top() {
            r.y
        } else if self.bottom() {
            r.bottom()
        } else {
            r.mid_y()
        };
        (x, y)
    }
}

/// The resize handle of card `s` (on screen) at `x`, `y`: corners first, then edges.
pub fn handle_at(s: &Rect, x: f64, y: f64) -> Option<Handle> {
    let k = HANDLE;
    if x < s.x - k || x > s.right() + k || y < s.y - k || y > s.bottom() + k {
        return None;
    }
    let near = |a: f64, b: f64, k: f64| (a - b).abs() <= k;
    let kc = k + 4.0;
    let (l, r, t, b) = (
        near(x, s.x, kc),
        near(x, s.right(), kc),
        near(y, s.y, kc),
        near(y, s.bottom(), kc),
    );
    match (l, r, t, b) {
        (true, _, true, _) => return Some(Handle::NW),
        (_, true, true, _) => return Some(Handle::NE),
        (true, _, _, true) => return Some(Handle::SW),
        (_, true, _, true) => return Some(Handle::SE),
        _ => {}
    }
    if near(x, s.x, k) {
        Some(Handle::W)
    } else if near(x, s.right(), k) {
        Some(Handle::E)
    } else if near(y, s.y, k) {
        Some(Handle::N)
    } else if near(y, s.bottom(), k) {
        Some(Handle::S)
    } else {
        None
    }
}

/// The middle of a card's done checkbox, at its top right (`r` on screen), or top left
/// when it's written right to left.
pub fn check_spot(r: &Rect, it: &Item, zoom: f64) -> (f64, f64) {
    let inset = (PAD + CHECK_R - 2.0) * zoom;
    let y = match (Theme::now(), it.kind) {
        (Theme::Nodes, CardKind::Title) => HEAD_H / 2.0,
        _ => title_top(it) + title_h(it, 1) / 2.0,
    };
    (
        if rtl(it) {
            r.x + inset
        } else {
            r.right() - inset
        },
        r.y + y * zoom,
    )
}

/// The strip above a card (`r` on screen) holding its label, if it's shown at `zoom`.
pub fn label_rect(r: &Rect, zoom: f64) -> Option<Rect> {
    (zoom >= LABEL_ZOOM).then(|| Rect::new(r.x, r.y - LABEL_H * zoom, r.w * 0.75, LABEL_H * zoom))
}

/// The card in world units, once it's placed.
pub fn rect(it: &Item) -> Option<Rect> {
    let [x, y] = it.pos?;
    let (w, h) = size(it);
    Some(Rect::new(x, y, w, h))
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

/// The frame around a group's cards; when it's folded, the small card in their place.
pub fn group_rect(r: &Roadmap, id: &str) -> Option<Rect> {
    let b = r.members(id).filter_map(rect).reduce(union)?;
    let (x, y) = (b.x - GROUP_PAD, b.y - GROUP_TOP);
    Some(if r.group(id)?.folded {
        Rect::new(x, y, FOLD_W, FOLD_H)
    } else {
        Rect::new(x, y, b.w + 2.0 * GROUP_PAD, b.h + GROUP_TOP + GROUP_PAD)
    })
}

/// Where a card is seen: its folded group's place, when it's in one.
pub fn shown_rect(r: &Roadmap, it: &Item) -> Option<Rect> {
    if r.is_folded(it) {
        group_rect(r, it.group.as_deref()?)
    } else {
        rect(it)
    }
}

/// The middle of a group's fold button (`r` on screen).
pub fn fold_spot(r: &Rect, folded: bool, zoom: f64) -> (f64, f64) {
    let y = if folded { FOLD_H } else { GROUP_HEAD } / 2.0;
    (r.x + 22.0 * zoom, r.y + y * zoom)
}

/// Cards `moved` from where they were in `base` join the group whose frame they're now
/// in, and leave the one they're out of. Groups moved whole stay as they are.
pub fn regroup(d: &mut Roadmap, base: &Roadmap, moved: &[String]) {
    let whole: Vec<String> = base.whole_groups(moved).into_iter().map(|g| g.id).collect();
    let frames: Vec<(String, Rect)> = base
        .groups
        .iter()
        .filter(|g| !g.folded && !whole.contains(&g.id))
        .filter_map(|g| Some((g.id.clone(), group_rect(base, &g.id)?)))
        .collect();
    for id in moved {
        let Some(it) = d.item_mut(id) else { continue };
        if it.group.as_ref().is_some_and(|g| whole.contains(g)) {
            continue;
        }
        let Some(r) = rect(it) else { continue };
        let inside = |f: &Rect| f.contains(r.x + r.w / 2.0, r.mid_y());
        let own = it.group.clone();
        it.group = frames
            .iter()
            .filter(|(_, f)| inside(f))
            .max_by_key(|(g, _)| Some(g) == own.as_ref())
            .map(|(g, _)| g.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

    /// The way out of the card on this side.
    pub fn normal(self) -> (f64, f64) {
        match self {
            Side::Top => (0.0, -1.0),
            Side::Right => (1.0, 0.0),
            Side::Bottom => (0.0, 1.0),
            Side::Left => (-1.0, 0.0),
        }
    }
}

pub fn port(r: &Rect, s: Side) -> (f64, f64) {
    match s {
        Side::Top => (r.x + r.w / 2.0, r.y),
        Side::Right => (r.right(), r.mid_y()),
        Side::Bottom => (r.x + r.w / 2.0, r.bottom()),
        Side::Left => (r.x, r.mid_y()),
    }
}

/// Which sides a wire from `a` to `b` leaves and enters by. Cards above or below each
/// other are wired top to bottom, which is preferred; cards side by side, across.
pub fn sides(a: &Rect, b: &Rect) -> (Side, Side) {
    let below = b.mid_y() >= a.mid_y();
    let right = b.x + b.w / 2.0 >= a.x + a.w / 2.0;
    let vgap = if below {
        b.y - a.bottom()
    } else {
        a.y - b.bottom()
    };
    let hgap = if right {
        b.x - a.right()
    } else {
        a.x - b.right()
    };
    let vertical = if vgap >= 0.0 && hgap >= 0.0 {
        vgap * 1.6 >= hgap
    } else {
        vgap >= hgap
    };
    match (vertical, below, right) {
        (true, true, _) => (Side::Bottom, Side::Top),
        (true, false, _) => (Side::Top, Side::Bottom),
        (false, _, true) => (Side::Right, Side::Left),
        (false, _, false) => (Side::Left, Side::Right),
    }
}

/// A wire's curve from `p0` leaving by `s0` to `p1` entering by `s1` (screen points).
/// With no `s1` (a wire being dragged), it just ends at `p1`.
pub fn wire(
    p0: (f64, f64),
    s0: Side,
    p1: (f64, f64),
    s1: Option<Side>,
    zoom: f64,
) -> [(f64, f64); 4] {
    // Each end goes straight out as far as halfway across the gap between the cards, so
    // the wire never doubles back; when there's no gap, far enough to get round them.
    let out = (p1.0 - p0.0) * s0.normal().0 + (p1.1 - p0.1) * s0.normal().1;
    let k = if out > 0.0 {
        out * 0.5
    } else {
        ((p1.0 - p0.0).hypot(p1.1 - p0.1) * 0.4).max(36.0 * zoom)
    };
    let n0 = s0.normal();
    let c1 = (p0.0 + n0.0 * k, p0.1 + n0.1 * k);
    let c2 = match s1 {
        Some(s) => {
            let n = s.normal();
            (p1.0 + n.0 * k, p1.1 + n.1 * k)
        }
        None => p1,
    };
    [p0, c1, c2, p1]
}

/// A wire's four curve points.
pub type Curve = [(f64, f64); 4];

/// The wire between two placed cards, on screen, and the sides it uses. None when both
/// are tucked away in the same folded group.
pub fn link_wire(r: &Roadmap, a: &Item, b: &Item, cam: &Camera) -> Option<(Curve, Side, Side)> {
    if a.group == b.group && r.is_folded(a) {
        return None;
    }
    let (ra, rb) = (
        cam.screen_rect(&shown_rect(r, a)?),
        cam.screen_rect(&shown_rect(r, b)?),
    );
    let (sa, sb) = sides(&ra, &rb);
    Some((
        wire(port(&ra, sa), sa, port(&rb, sb), Some(sb), cam.zoom),
        sa,
        sb,
    ))
}

pub fn bezier(p: &[(f64, f64); 4], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p[0].0 + b * p[1].0 + c * p[2].0 + d * p[3].0,
        a * p[0].1 + b * p[1].1 + c * p[2].1 + d * p[3].1,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Body,
    /// A dot on one side: dragging it draws a wire to what comes next.
    Port(Side),
    /// The done checkbox.
    Check,
    /// A corner or edge of the selected card, for resizing it.
    Resize(Handle),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hit {
    #[default]
    None,
    Card(usize, Part),
    /// A wire (from index, to index).
    Wire(usize, usize),
    /// A group's name strip; `true` on its fold button.
    Group(usize, bool),
    Minimap,
}

/// The order cards are drawn in: `top` (the selected one) last, so it's on top.
pub fn order(r: &Roadmap, top: Option<usize>) -> Vec<usize> {
    let mut v: Vec<usize> = (0..r.items.len())
        .filter(|&i| Some(i) != top)
        .chain(top.filter(|&t| t < r.items.len()))
        .collect();
    v.retain(|&i| r.items[i].pos.is_some() && !r.is_folded(&r.items[i]));
    v
}

/// What's at `x`, `y` on screen. `map`, `wires`: whether the minimap and the wires
/// are shown.
#[allow(clippy::too_many_arguments)]
pub fn hit(
    r: &Roadmap,
    cam: &Camera,
    view: (f64, f64),
    x: f64,
    y: f64,
    top: Option<usize>,
    map: bool,
    wires: bool,
) -> Hit {
    if map
        && let Some(m) = minimap(r, cam, view.0, view.1, false)
        && m.panel.contains(x, y)
    {
        return Hit::Minimap;
    }
    let order = order(r, top);
    let reach = (PORT_R * cam.zoom).max(4.0) + 6.0;
    // The selected card's corners come first: they sit where nothing else does.
    let handles = top
        .and_then(|t| r.items.get(t).map(|it| (t, it)))
        .filter(|(_, it)| !it.locked && !r.is_folded(it))
        .and_then(|(t, it)| Some((t, cam.screen_rect(&rect(it)?))));
    if let Some((t, s)) = handles
        && let Some(h) = handle_at(&s, x, y).filter(|h| Handle::CORNERS.contains(h))
    {
        return Hit::Card(t, Part::Resize(h));
    }
    for &i in order.iter().rev() {
        let Some(wr) = rect(&r.items[i]) else {
            continue;
        };
        let s = cam.screen_rect(&wr);
        for side in Side::ALL {
            let p = port(&s, side);
            if (p.0 - x).hypot(p.1 - y) <= reach {
                return Hit::Card(i, Part::Port(side));
            }
        }
    }
    // Then its edges.
    if let Some((t, s)) = handles
        && let Some(h) = handle_at(&s, x, y)
    {
        return Hit::Card(t, Part::Resize(h));
    }
    for &i in order.iter().rev() {
        let it = &r.items[i];
        let Some(wr) = rect(it) else {
            continue;
        };
        let s = cam.screen_rect(&wr);
        if s.contains(x, y) {
            let (cx, cy) = check_spot(&s, it, cam.zoom);
            if it.kind != CardKind::Image
                && (cx - x).hypot(cy - y) <= (CHECK_R * cam.zoom).max(7.0) + 3.0
                && crate::progress::plan(r).cards[i].tickable(it.kind)
            {
                return Hit::Card(i, Part::Check);
            }
            return Hit::Card(i, Part::Body);
        }
        // Labels show on the selected card, and always on pictures.
        let labelled = top == Some(i) || it.kind == CardKind::Image;
        if labelled && !it.hide_label && label_rect(&s, cam.zoom).is_some_and(|l| l.contains(x, y))
        {
            return Hit::Card(i, Part::Body);
        }
    }
    for (i, g) in r.groups.iter().enumerate().rev() {
        let Some(f) = group_rect(r, &g.id).map(|f| cam.screen_rect(&f)) else {
            continue;
        };
        let tall = if g.folded { FOLD_H } else { GROUP_HEAD } * cam.zoom;
        if Rect::new(f.x, f.y, f.w, tall.max(16.0)).contains(x, y) {
            let (bx, by) = fold_spot(&f, g.folded, cam.zoom);
            let on = (bx - x).hypot(by - y) <= (13.0 * cam.zoom).max(8.0);
            return Hit::Group(i, on);
        }
    }
    for (a, b) in r.links().into_iter().filter(|_| wires) {
        let (Some(ia), Some(ib)) = (r.item_index(&a), r.item_index(&b)) else {
            continue;
        };
        let Some((w, _, _)) = link_wire(r, &r.items[ia], &r.items[ib], cam) else {
            continue;
        };
        if (0..=40)
            .map(|k| bezier(&w, k as f64 / 40.0))
            .any(|(px, py)| (px - x).hypot(py - y) <= 6.0)
        {
            return Hit::Wire(ia, ib);
        }
    }
    Hit::None
}

/// Something to arrange: a card, or a group with its cards.
struct Block {
    w: f64,
    h: f64,
    /// Where it is now, to keep the left-to-right order.
    x: f64,
    /// The blocks wired into it.
    after: Vec<usize>,
}

/// How many wires deep each block is: 0 when nothing leads into it. Two groups can be
/// wired both ways; the wire that closes such a loop is left out.
fn levels(blocks: &[Block]) -> Vec<usize> {
    fn level(i: usize, blocks: &[Block], memo: &mut [Option<usize>], open: &mut [bool]) -> usize {
        if let Some(l) = memo[i] {
            return l;
        }
        open[i] = true;
        let mut l = 0;
        for &a in &blocks[i].after {
            if !open[a] {
                l = l.max(level(a, blocks, memo, open) + 1);
            }
        }
        open[i] = false;
        memo[i] = Some(l);
        l
    }
    let mut memo = vec![None; blocks.len()];
    let mut open = vec![false; blocks.len()];
    (0..blocks.len())
        .map(|i| level(i, blocks, &mut memo, &mut open))
        .collect()
}

/// A row per wire depth, so wires run top to bottom, each row centred on x = 0.
fn flow(blocks: &[Block]) -> Vec<[f64; 2]> {
    let mut rows: Vec<Vec<usize>> = vec![];
    for (i, l) in levels(blocks).into_iter().enumerate() {
        if rows.len() <= l {
            rows.resize(l + 1, vec![]);
        }
        rows[l].push(i);
    }
    let mut out = vec![[0.0, 0.0]; blocks.len()];
    let mut y = 0.0;
    for row in &mut rows {
        row.sort_by(|&a, &b| blocks[a].x.total_cmp(&blocks[b].x));
        let total: f64 = row.iter().map(|&i| blocks[i].w + GAP_X).sum::<f64>() - GAP_X;
        let mut x = -total / 2.0;
        let mut tallest: f64 = 0.0;
        for &i in row.iter() {
            out[i] = [x, y];
            x += blocks[i].w + GAP_X;
            tallest = tallest.max(blocks[i].h);
        }
        y += tallest + GAP_Y;
    }
    out
}

/// Where every card goes when tidied: in rows by wire depth, keeping their left-to-right
/// order. Each group is arranged by itself, then placed as one block.
pub fn tidy(r: &Roadmap) -> HashMap<String, [f64; 2]> {
    // Which block each card is in: its group's, or one of its own.
    let mut blocks: Vec<Block> = vec![];
    let mut inside: Vec<Vec<(usize, [f64; 2])>> = vec![];
    let mut of = vec![0; r.items.len()];
    let card = |it: &Item| {
        let (w, h) = size(it);
        Block {
            w,
            h,
            x: it.pos.map_or(0.0, |p| p[0]),
            after: vec![],
        }
    };
    for g in &r.groups {
        let cards: Vec<usize> = (0..r.items.len())
            .filter(|&i| r.items[i].group.as_deref() == Some(g.id.as_str()))
            .collect();
        if cards.is_empty() {
            continue;
        }
        let parts: Vec<Block> = cards
            .iter()
            .map(|&i| Block {
                after: cards
                    .iter()
                    .enumerate()
                    .filter(|&(_, &c)| r.items[i].after.contains(&r.items[c].id))
                    .map(|(k, _)| k)
                    .collect(),
                ..card(&r.items[i])
            })
            .collect();
        let spots = flow(&parts);
        let b = spots
            .iter()
            .zip(&parts)
            .map(|(p, b)| Rect::new(p[0], p[1], b.w, b.h))
            .reduce(union)
            .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
        for &i in &cards {
            of[i] = blocks.len();
        }
        inside.push(
            cards
                .iter()
                .zip(&spots)
                .map(|(&i, p)| (i, [p[0] - b.x + GROUP_PAD, p[1] - b.y + GROUP_TOP]))
                .collect(),
        );
        blocks.push(Block {
            w: if g.folded {
                FOLD_W
            } else {
                b.w + 2.0 * GROUP_PAD
            },
            h: if g.folded {
                FOLD_H
            } else {
                b.h + GROUP_TOP + GROUP_PAD
            },
            x: parts.iter().map(|p| p.x).fold(f64::MAX, f64::min),
            after: vec![],
        });
    }
    for (i, it) in r.items.iter().enumerate() {
        if it.group.as_deref().is_none_or(|g| r.group(g).is_none()) {
            of[i] = blocks.len();
            blocks.push(card(it));
            inside.push(vec![(i, [0.0, 0.0])]);
        }
    }
    for (i, it) in r.items.iter().enumerate() {
        for a in it.after.iter().filter_map(|a| r.item_index(a)) {
            let (from, to) = (of[a], of[i]);
            if from != to && !blocks[to].after.contains(&from) {
                blocks[to].after.push(from);
            }
        }
    }
    let spots = flow(&blocks);
    let mut out = HashMap::new();
    for (p, cards) in spots.iter().zip(&inside) {
        for (i, q) in cards {
            out.insert(r.items[*i].id.clone(), [p[0] + q[0], p[1] + q[1]]);
        }
    }
    out
}

/// Everything placed, in world units, with the groups' frames.
pub fn bounds(r: &Roadmap) -> Option<Rect> {
    r.items
        .iter()
        .filter(|it| !r.is_folded(it))
        .filter_map(rect)
        .chain(r.groups.iter().filter_map(|g| group_rect(r, &g.id)))
        .reduce(union)
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// The nearest free spot from `x`, `y` for a card of `size`, looking along `step`, clear
/// of the other cards and of any group but its own.
#[allow(clippy::too_many_arguments)]
pub fn free_spot(
    r: &Roadmap,
    x: f64,
    y: f64,
    size: (f64, f64),
    ignore: &str,
    group: Option<&str>,
    step: (f64, f64),
) -> [f64; 2] {
    let taken: Vec<Rect> = r
        .items
        .iter()
        .filter(|it| it.id != ignore && !r.is_folded(it))
        .filter_map(rect)
        .chain(
            r.groups
                .iter()
                .filter(|g| Some(g.id.as_str()) != group)
                .filter_map(|g| group_rect(r, &g.id)),
        )
        .collect();
    let (mut x, mut y) = (x, y);
    for _ in 0..400 {
        let cand = Rect::new(x, y, size.0, size.1).grow(14.0);
        if !taken.iter().any(|o| overlaps(&cand, o)) {
            break;
        }
        x += step.0;
        y += step.1;
    }
    [x, y]
}

/// Gives every card without a place one: all tidied when none has one yet, otherwise
/// each below what leads into it, or below everything.
pub fn place_missing(r: &mut Roadmap) {
    if r.items.iter().all(|i| i.pos.is_none()) {
        let spots = tidy(r);
        for it in &mut r.items {
            it.pos = spots.get(&it.id).copied();
        }
        return;
    }
    for n in 0..r.items.len() {
        if r.items[n].pos.is_some() {
            continue;
        }
        let it = &r.items[n];
        let anchor = it
            .after
            .iter()
            .filter_map(|a| r.item(a))
            .filter_map(rect)
            .max_by(|a, b| a.bottom().total_cmp(&b.bottom()));
        let spot = match (anchor, bounds(r)) {
            (Some(a), _) => free_spot(
                r,
                a.x,
                a.bottom() + GAP_Y,
                size(it),
                &it.id,
                it.group.as_deref(),
                (CARD_W + GAP_X, 0.0),
            ),
            (None, Some(b)) => free_spot(
                r,
                b.x,
                b.bottom() + GAP_Y,
                size(it),
                &it.id,
                it.group.as_deref(),
                (CARD_W + GAP_X, 0.0),
            ),
            (None, None) => [0.0, 0.0],
        };
        r.items[n].pos = Some(spot);
    }
}

pub struct Minimap {
    pub panel: Rect,
    /// The world area it shows.
    pub world: Rect,
    pub scale: f64,
    pub ox: f64,
    pub oy: f64,
}

impl Minimap {
    pub fn to_map(&self, wx: f64, wy: f64) -> (f64, f64) {
        (
            self.ox + (wx - self.world.x) * self.scale,
            self.oy + (wy - self.world.y) * self.scale,
        )
    }
    pub fn to_world(&self, mx: f64, my: f64) -> (f64, f64) {
        (
            self.world.x + (mx - self.ox) / self.scale,
            self.world.y + (my - self.oy) / self.scale,
        )
    }
}

/// The overview in the bottom right corner; none while the space is empty, the view too
/// small for it, or everything in view already (unless it's being `held`).
pub fn minimap(r: &Roadmap, cam: &Camera, w: f64, h: f64, held: bool) -> Option<Minimap> {
    if w < 520.0 || h < 320.0 {
        return None;
    }
    let b = bounds(r)?;
    let (vx, vy) = cam.world(0.0, 0.0);
    let (vx1, vy1) = cam.world(w, h);
    if !held && b.x >= vx && b.y >= vy && b.right() <= vx1 && b.bottom() <= vy1 {
        return None;
    }
    let x0 = b.x.min(vx) - 60.0;
    let y0 = b.y.min(vy) - 60.0;
    let x1 = b.right().max(vx1) + 60.0;
    let y1 = b.bottom().max(vy1) + 60.0;
    let world = Rect::new(x0, y0, x1 - x0, y1 - y0);
    let under = if Theme::now() == Theme::Nodes {
        MAP_MARGIN
    } else {
        MAP_BOTTOM
    };
    let panel = Rect::new(w - MAP_W - MAP_MARGIN, h - MAP_H - under, MAP_W, MAP_H);
    let inner = 10.0;
    let scale = ((MAP_W - 2.0 * inner) / world.w).min((MAP_H - 2.0 * inner) / world.h);
    let ox = panel.x + (MAP_W - world.w * scale) / 2.0;
    let oy = panel.y + (MAP_H - world.h * scale) / 2.0;
    Some(Minimap {
        panel,
        world,
        scale,
        ox,
        oy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(r: &mut Roadmap, id: &str, kind: CardKind, notes: &str) {
        r.add_item(Item {
            id: id.into(),
            title: id.into(),
            notes: notes.into(),
            kind,
            ..Default::default()
        });
    }

    /// One line of description text.
    fn line() -> f64 {
        text::lines(Style::Body, "x", 100.0).height(1)
    }

    fn roadmap() -> Roadmap {
        let mut r = Roadmap::default();
        card(&mut r, "x", CardKind::Title, "");
        card(&mut r, "y", CardKind::Description, "Some words");
        card(&mut r, "z", CardKind::Description, "");
        r.link("x", "y").unwrap();
        r.link("x", "z").unwrap();
        r
    }

    #[test]
    fn cards_grow_with_their_text() {
        let mut r = roadmap();
        let short = size(r.item("y").unwrap()).1;
        r.item_mut("y").unwrap().notes = "word ".repeat(60);
        assert!(size(r.item("y").unwrap()).1 > short + 3.0 * line());
        r.item_mut("y").unwrap().notes = "word ".repeat(1000);
        assert_eq!(shown_lines(r.item("y").unwrap()).1, MAX_BODY_LINES);
        assert!(size(r.item("x").unwrap()).1 < short); // a one-line title card is short
    }

    #[test]
    fn wires_run_top_to_bottom_when_cards_are_stacked() {
        let a = Rect::new(0.0, 0.0, 300.0, 100.0);
        assert_eq!(
            sides(&a, &Rect::new(40.0, 220.0, 300.0, 100.0)),
            (Side::Bottom, Side::Top)
        );
        assert_eq!(
            sides(&a, &Rect::new(-40.0, -300.0, 300.0, 100.0)),
            (Side::Top, Side::Bottom)
        );
        assert_eq!(
            sides(&a, &Rect::new(420.0, 10.0, 300.0, 100.0)),
            (Side::Right, Side::Left)
        );
        assert_eq!(
            sides(&a, &Rect::new(-420.0, 10.0, 300.0, 100.0)),
            (Side::Left, Side::Right)
        );
        // Diagonal, more below than beside: still top to bottom.
        assert_eq!(
            sides(&a, &Rect::new(380.0, 180.0, 300.0, 100.0)),
            (Side::Bottom, Side::Top)
        );
    }

    #[test]
    fn tidy_flows_down_by_depth() {
        let mut r = roadmap();
        place_missing(&mut r);
        let pos = |id: &str| r.item(id).unwrap().pos.unwrap();
        assert!(pos("y")[1] > pos("x")[1]);
        assert_eq!(pos("y")[1], pos("z")[1]); // same depth, same row
        assert_eq!(pos("x")[0], -CARD_W / 2.0); // a row of one is centred
        assert_eq!(pos("z")[0] - pos("y")[0], CARD_W + GAP_X);
    }

    #[test]
    fn new_cards_go_below_what_leads_into_them() {
        let mut r = roadmap();
        place_missing(&mut r);
        r.add_item(Item {
            id: "n".into(),
            title: "n".into(),
            after: vec!["y".into()],
            ..Default::default()
        });
        place_missing(&mut r);
        let (y, n) = (
            rect(r.item("y").unwrap()).unwrap(),
            rect(r.item("n").unwrap()).unwrap(),
        );
        assert_eq!(n.y, y.bottom() + GAP_Y);
    }

    #[test]
    fn hits_ports_cards_and_wires() {
        let mut r = roadmap();
        place_missing(&mut r);
        let cam = Camera {
            zoom: 1.0,
            x: -500.0,
            y: -50.0,
        };
        let view = (300.0, 200.0); // too small for the minimap
        let ix = r.item_index("x").unwrap();
        let x = cam.screen_rect(&rect(r.item("x").unwrap()).unwrap());
        assert_eq!(
            hit(&r, &cam, view, x.x + 40.0, x.mid_y(), None, true, true),
            Hit::Card(ix, Part::Body)
        );
        let (bx, by) = port(&x, Side::Bottom);
        assert_eq!(
            hit(&r, &cam, view, bx, by + 3.0, None, true, true),
            Hit::Card(ix, Part::Port(Side::Bottom))
        );
        let (tx, ty) = port(&x, Side::Top);
        assert_eq!(
            hit(&r, &cam, view, tx, ty - 3.0, None, true, true),
            Hit::Card(ix, Part::Port(Side::Top))
        );
        let iy = r.item_index("y").unwrap();
        let (w, sa, sb) = link_wire(&r, r.item("x").unwrap(), r.item("y").unwrap(), &cam).unwrap();
        assert_eq!((sa, sb), (Side::Bottom, Side::Top));
        let mid = bezier(&w, 0.5);
        assert_eq!(
            hit(&r, &cam, view, mid.0, mid.1, None, true, true),
            Hit::Wire(ix, iy)
        );
        assert_eq!(
            hit(&r, &cam, view, -2000.0, -2000.0, None, true, true),
            Hit::None
        );
    }

    #[test]
    fn hits_the_checkbox_handles_and_label() {
        let mut r = roadmap();
        place_missing(&mut r);
        let cam = Camera {
            zoom: 1.0,
            x: -500.0,
            y: -50.0,
        };
        let view = (300.0, 200.0);
        let ix = r.item_index("x").unwrap();
        let it = r.item("x").unwrap();
        let s = cam.screen_rect(&rect(it).unwrap());
        let at = |r: &Roadmap, x: f64, y: f64| hit(r, &cam, view, x, y, Some(ix), true, true);
        // The selected card has handles at its corners and along its edges.
        assert_eq!(
            at(&r, s.right() - 2.0, s.bottom() - 2.0),
            Hit::Card(ix, Part::Resize(Handle::SE))
        );
        assert_eq!(
            at(&r, s.x - 3.0, s.y + 6.0),
            Hit::Card(ix, Part::Resize(Handle::NW))
        );
        assert_eq!(
            at(&r, s.x + 40.0, s.bottom() + 2.0),
            Hit::Card(ix, Part::Resize(Handle::S))
        );
        assert_eq!(
            at(&r, s.right() + 3.0, s.y + 14.0),
            Hit::Card(ix, Part::Resize(Handle::E))
        );
        assert_eq!(at(&r, s.x + 20.0, s.y - 12.0), Hit::Card(ix, Part::Body));
        // A card that isn't selected, or is locked, has none.
        let none = hit(
            &r,
            &cam,
            view,
            s.right() - 2.0,
            s.bottom() - 2.0,
            None,
            true,
            true,
        );
        assert_eq!(none, Hit::Card(ix, Part::Body));
        r.item_mut("x").unwrap().locked = true;
        assert_eq!(
            at(&r, s.right() - 2.0, s.bottom() - 2.0),
            Hit::Card(ix, Part::Body)
        );
        // Wider cards wrap later.
        r.item_mut("y").unwrap().notes = "word ".repeat(40);
        let narrow = text_lines(r.item("y").unwrap()).1;
        r.item_mut("y").unwrap().width = Some(600.0);
        assert!(text_lines(r.item("y").unwrap()).1 < narrow);
        assert_eq!(size(r.item("y").unwrap()).0, 600.0);
    }

    #[test]
    fn cards_made_taller_or_shorter_show_more_or_less_text() {
        let mut r = roadmap();
        let y = r.item_mut("y").unwrap();
        y.notes = "word ".repeat(400);
        let fitted = shown_lines(y).1;
        assert_eq!(fitted, MAX_BODY_LINES);
        y.height = Some(auto_h(y) + 5.0 * line());
        assert_eq!(shown_lines(y).1, MAX_BODY_LINES + 5);
        y.height = Some(min_h(y) + BODY_GAP + 2.0 * line());
        assert_eq!(shown_lines(y), (1, 2));
        // Never smaller than one line of title.
        y.height = Some(10.0);
        assert_eq!(size(y).1, min_h(y));
        assert_eq!(shown_lines(y).1, 0);
    }

    #[test]
    fn image_cards_take_their_pictures_shape() {
        let mut r = roadmap();
        r.add_item(Item {
            id: "i".into(),
            kind: CardKind::Image,
            aspect: Some(0.5),
            width: Some(400.0),
            ..Default::default()
        });
        let i = r.item_mut("i").unwrap();
        assert_eq!(size(i), (400.0, 200.0));
        assert_eq!(shown_lines(i), (0, 0));
        i.width = Some(50.0);
        assert_eq!(size(i).0, MIN_IMAGE_W);
        i.height = Some(300.0);
        assert_eq!(size(i), (MIN_IMAGE_W, 300.0));
    }

    #[test]
    fn handles_are_found_at_corners_before_edges() {
        let s = Rect::new(100.0, 100.0, 200.0, 100.0);
        assert_eq!(handle_at(&s, 101.0, 101.0), Some(Handle::NW));
        assert_eq!(handle_at(&s, 298.0, 199.0), Some(Handle::SE));
        assert_eq!(handle_at(&s, 200.0, 103.0), Some(Handle::N));
        assert_eq!(handle_at(&s, 96.0, 150.0), Some(Handle::W));
        assert_eq!(handle_at(&s, 200.0, 150.0), None);
        assert_eq!(handle_at(&s, 400.0, 150.0), None);
        assert!(Handle::SE.sideways() && Handle::SE.upways() && !Handle::E.upways());
    }

    #[test]
    fn camera_zooms_around_the_pointer_and_fits() {
        let mut c = Camera::default();
        let before = c.world(300.0, 200.0);
        c.zoom_at(2.0, 300.0, 200.0);
        let after = c.world(300.0, 200.0);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
        let b = Rect::new(0.0, 0.0, 2000.0, 500.0);
        let f = Camera::fit(&b, 1000.0, 700.0);
        assert!(f.sx(0.0) >= 0.0 && f.sx(2000.0) <= 1000.0);
        let end = Camera::default().lerp(&f, 1.0, 1000.0, 700.0);
        assert!((end.zoom - f.zoom).abs() < 1e-9);
    }

    #[test]
    fn wires_dont_double_back() {
        // Far to the side, a little below: the curve only ever goes down.
        let w = wire(
            (0.0, 0.0),
            Side::Bottom,
            (500.0, 60.0),
            Some(Side::Top),
            1.0,
        );
        let ys: Vec<f64> = (0..=40).map(|k| bezier(&w, k as f64 / 40.0).1).collect();
        assert!(ys.windows(2).all(|y| y[1] >= y[0]), "{ys:?}");
    }

    #[test]
    fn headings_cant_be_ticked_but_their_steps_can() {
        let mut r = roadmap();
        r.item_mut("x").unwrap().after.clear();
        place_missing(&mut r);
        let cam = Camera {
            zoom: 1.0,
            x: -500.0,
            y: -50.0,
        };
        for (id, part) in [("x", Part::Body), ("y", Part::Check)] {
            let i = r.item_index(id).unwrap();
            let s = cam.screen_rect(&rect(&r.items[i]).unwrap());
            let (x, y) = check_spot(&s, &r.items[i], 1.0);
            assert_eq!(
                hit(&r, &cam, (300.0, 200.0), x, y, None, true, true),
                Hit::Card(i, part)
            );
        }
        // Written right to left, the checkbox is on the left.
        let y = r.item_mut("y").unwrap();
        y.title = "تصميم".into();
        let s = Rect::new(0.0, 0.0, 300.0, 100.0);
        assert!(check_spot(&s, y, 1.0).0 < 50.0);
    }

    fn grouped() -> (Roadmap, String) {
        let mut r = roadmap();
        place_missing(&mut r);
        let g = r.add_group("Phase", &["y".into(), "z".into()]);
        (r, g)
    }

    #[test]
    fn groups_frame_their_cards_and_fold() {
        let (mut r, g) = grouped();
        let f = group_rect(&r, &g).unwrap();
        for id in ["y", "z"] {
            let c = rect(r.item(id).unwrap()).unwrap();
            assert!(f.contains(c.x, c.y) && f.contains(c.right(), c.bottom()));
        }
        let cam = Camera {
            zoom: 1.0,
            x: f.x - 50.0,
            y: f.y - 50.0,
        };
        let at = |r: &Roadmap, x: f64, y: f64| hit(r, &cam, (300.0, 200.0), x, y, None, true, true);
        assert_eq!(at(&r, 200.0, 70.0), Hit::Group(0, false));
        assert_eq!(at(&r, 72.0, 70.0), Hit::Group(0, true));
        r.group_mut(&g).unwrap().folded = true;
        assert_eq!(order(&r, None), [r.item_index("x").unwrap()]);
        assert_eq!(group_rect(&r, &g).unwrap().h, FOLD_H);
        let (x, y, z) = (
            r.item("x").unwrap(),
            r.item("y").unwrap(),
            r.item("z").unwrap(),
        );
        assert!(link_wire(&r, x, y, &cam).is_some() && link_wire(&r, y, z, &cam).is_none());
    }

    #[test]
    fn cards_join_and_leave_groups_as_they_are_dragged() {
        let (base, g) = grouped();
        let f = group_rect(&base, &g).unwrap();
        let drag = |id: &str, to: [f64; 2]| {
            let mut d = base.clone();
            d.item_mut(id).unwrap().pos = Some(to);
            regroup(&mut d, &base, &[id.to_string()]);
            d.item(id).unwrap().group.clone()
        };
        assert_eq!(drag("x", [f.x + 100.0, f.y + 60.0]), Some(g.clone()));
        let y = base.item("y").unwrap().pos.unwrap();
        assert_eq!(drag("y", [y[0] - 12.0, y[1]]), Some(g.clone()));
        assert_eq!(drag("y", [y[0], y[1] + 900.0]), None);
        // Moved whole, a group stays together wherever it goes.
        let mut d = base.clone();
        for id in ["y", "z"] {
            d.item_mut(id).unwrap().pos = Some([5000.0, 5000.0]);
        }
        regroup(&mut d, &base, &["y".into(), "z".into()]);
        assert_eq!(d.members(&g).count(), 2);
    }

    #[test]
    fn tidying_keeps_groups_apart_even_when_wired_both_ways() {
        let mut r = roadmap();
        for id in ["p", "q"] {
            card(&mut r, id, CardKind::Description, "");
        }
        r.link("y", "p").unwrap();
        r.link("q", "z").unwrap();
        place_missing(&mut r);
        let a = r.add_group("A", &["y".into(), "z".into()]);
        let b = r.add_group("B", &["p".into(), "q".into()]);
        for (id, p) in tidy(&r) {
            r.item_mut(&id).unwrap().pos = Some(p);
        }
        let (fa, fb) = (group_rect(&r, &a).unwrap(), group_rect(&r, &b).unwrap());
        assert!(!overlaps(&fa, &fb));
        assert!(!overlaps(&fa, &rect(r.item("x").unwrap()).unwrap()));
        // New cards keep out of other groups too.
        let spot = free_spot(
            &r,
            fa.x + 30.0,
            fa.y + 5.0,
            (300.0, 60.0),
            "",
            None,
            (0.0, 24.0),
        );
        assert!(!overlaps(&fa, &Rect::new(spot[0], spot[1], 300.0, 60.0)));
    }

    #[test]
    fn minimap_maps_both_ways() {
        let mut r = roadmap();
        place_missing(&mut r);
        let m = minimap(&r, &Camera::default(), 1200.0, 800.0, false).unwrap();
        let (mx, my) = m.to_map(100.0, 50.0);
        let (wx, wy) = m.to_world(mx, my);
        assert!((wx - 100.0).abs() < 1e-6 && (wy - 50.0).abs() < 1e-6);
        assert!(m.panel.contains(mx, my));
        // With everything in view there's nothing for it to show.
        let all = Camera::fit(&bounds(&r).unwrap(), 1200.0, 800.0);
        assert!(minimap(&r, &all, 1200.0, 800.0, false).is_none());
    }
}
