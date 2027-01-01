//! What the app knows and does, apart from the window: the open roadmap, the selection,
//! dragging, the commands, undo and saving. The window (`ui`) feeds it pointer moves and
//! keys, and shows what it says.
//!
//! - Double-click a card to edit it right there; double-click empty space (or press
//!   Space or "/") to open Spotlight and add a Title or Description card.
//! - Drag a card (or the label above it) to move it; drag empty space to select the
//!   cards in a box; the middle button pans. Shift- or Ctrl-click adds a card to the
//!   selection, or takes it out. The wheel zooms around the pointer; a touchpad pans.
//! - Drag from any of a card's four dots to another card to wire them. Let go in empty
//!   space, or just click the dot, and Spotlight adds the next card there, wired.
//! - The ring at a card's top right marks it done.
//! - A group's name strip moves the whole group; its arrow folds it. Cards dragged into
//!   or out of a group's frame join or leave it.

use crate::clip::{self, Clip};
use crate::gfx::{Gfx, Pt, Rect};
use crate::model::{CardKind, Group, Item, LinkError, Roadmap, Status, now_ms, uid};
use crate::progress;
use crate::space::{self, Camera, Handle, Hit, Part, Sel, Side};
use crate::space_draw::{self, SpaceScene};
use crate::store::Store;
use crate::theme::{self, Face, Palette, Theme};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

const ANIM_SECS: f64 = 0.38;
const UNDO_LIMIT: usize = 200;
/// Typing into the same field within this many ms is one step of undo.
const COALESCE_MS: f64 = 1500.0;
/// What copied cards are kept under on the clipboard, so they can be told from text.
const CLIP_KEY: &str = "roadmapCards";
const CLIP_GROUPS: &str = "roadmapGroups";

/// Cards land on this grid, so they line up easily.
fn snap(v: f64) -> f64 {
    (v / 12.0).round() * 12.0
}

#[derive(Clone, Debug, Default)]
pub enum Dragging {
    #[default]
    None,
    /// Moving the selected cards (where each started); `press` is the one grabbed
    /// (empty when it was a group's name).
    Move {
        press: String,
        cards: Vec<(String, [f64; 2])>,
    },
    /// Grabbed a locked card: it stays put.
    Locked,
    Wire {
        from: usize,
        side: Side,
    },
    Pan {
        cam: Camera,
    },
    Minimap,
    /// Selecting the cards in a box; `base` were selected before it.
    Marquee {
        base: Vec<String>,
    },
    /// Drawing a line across wires to cut them (screen points).
    Cut {
        path: Vec<Pt>,
    },
    /// Resizing a card by one of its handles; `start` is where it was (world units).
    Resize {
        id: String,
        handle: Handle,
        start: Rect,
    },
}

#[derive(Default)]
struct Drag {
    kind: Dragging,
    base: Option<Roadmap>,
    changed: bool,
    from: Pt,
    /// What a second click in the same place was on.
    double: Option<Hit>,
}

/// What dragging on the canvas does: select (and move), pan, or cut wires.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Hand,
    Cut,
}

/// The pointer's shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Move,
    Cross,
    No,
    Resize(Handle),
}

/// Something the app can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Undo,
    Redo,
    AddCard,
    AddTitle,
    AddNext,
    AddImage,
    Tidy,
    Edit,
    Rename,
    ToggleKind,
    ToggleDone,
    ToggleLock,
    ToggleLabel,
    SetColor(&'static str),
    Align(&'static str),
    Copy,
    Cut,
    Paste,
    CopyText,
    Duplicate,
    Delete,
    SelectAll,
    BringToFront,
    FitText,
    Focus,
    OpenImage,
    ReplaceImage,
    InsertBetween,
    ReverseLink,
    Group,
    Ungroup,
    RenameGroup,
    FoldGroup,
    SetGroupColor(&'static str),
    SetTool(Tool),
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomReset,
    ToggleMinimap,
    ToggleConnections,
    ToggleNext,
    /// Show or hide the list of roadmaps, or of themes.
    Show(Panel),
    SetTheme(Theme),
    NewRoadmap,
    RenameRoadmap(String),
    DuplicateRoadmap(String),
    DeleteRoadmap(String),
    ExportCanvas,
    ExportMarkdown,
    ExportPicture,
    OpenFolder,
    Shortcuts,
    About,
}

/// What opens over the canvas from the buttons at the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Maps,
    Themes,
}

/// A row of a menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Do(String, Cmd),
    Sub(String, Vec<Row>),
    Line,
}

fn row(label: impl Into<String>, cmd: Cmd) -> Row {
    Row::Do(label.into(), cmd)
}

/// A choice in a menu, ticked when it's the one in use.
fn choice(on: bool, label: &str, cmd: Cmd) -> Row {
    row(format!("{}{label}", if on { "✓  " } else { "     " }), cmd)
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpotAction {
    New(CardKind),
    Goto(String),
    Connect(String),
    Do(Cmd),
}

/// A row in Spotlight.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotRow {
    /// The heading it's under.
    pub section: &'static str,
    /// Its picture, in Segoe Fluent Icons.
    pub icon: &'static str,
    pub title: String,
    pub sub: String,
    pub keys: &'static str,
    pub action: SpotAction,
}

/// Spotlight: the search box that adds and finds cards.
#[derive(Clone, Debug)]
pub struct Spot {
    /// Where it points to, on screen.
    pub at: Pt,
    pub text: String,
    pub rows: Vec<SpotRow>,
    pub on: usize,
    /// Where on the canvas (world units) a new card goes.
    world: Pt,
    /// The card a wire was dragged from when it opened.
    link: Option<String>,
    /// Which way to look for room when the spot for a new card is taken.
    step: Pt,
}

/// Editing a card right on the canvas.
#[derive(Clone, Debug)]
pub struct Editor {
    pub id: String,
    pub kind: CardKind,
    pub title: String,
    pub body: String,
    /// It's the text under the title that's being typed.
    pub in_body: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum NameFor {
    Roadmap(String),
    Group(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Name {
        heading: &'static str,
        text: String,
        hint: &'static str,
        what: NameFor,
    },
    DeleteRoadmap {
        id: String,
        name: String,
        body: String,
    },
    Shortcuts,
    About,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub undo: bool,
    pub n: u32,
}

/// What the toolbar over the cards has opened under itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BarMore {
    #[default]
    Nothing,
    Colors,
    Align,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    Canvas,
    Markdown,
    Picture,
}

impl Export {
    /// What its dialog says: the title, the kind of file, and its ending.
    pub fn dialog(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Export::Canvas => (
                "Export to Obsidian Canvas (choose a folder in your vault)",
                "Obsidian canvas",
                "canvas",
            ),
            Export::Markdown => ("Export as Markdown", "Markdown", "md"),
            Export::Picture => ("Export as Picture", "PNG picture", "png"),
        }
    }
}

/// Things only the window can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Give the keyboard to the canvas, or to a text box.
    FocusCanvas,
    FocusTitle {
        all: bool,
    },
    FocusBody,
    FocusSpot,
    PickImages {
        at: Pt,
        link: Option<String>,
    },
    ReplaceImage(String),
    Save {
        what: Export,
        name: String,
    },
    /// Show a file or folder in the program for it.
    Open(PathBuf),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

struct CamAnim {
    t0: Instant,
    from: Camera,
    to: Camera,
}

struct PosAnim {
    t0: Instant,
    moves: Vec<(String, [f64; 2], [f64; 2])>,
}

pub struct App {
    pub store: Store,
    /// The open roadmap. It's written to the store when saved.
    pub doc: Roadmap,
    pub cam: Camera,
    pub sel: Sel,
    /// The selected cards, when several are (the selection is the last of them).
    picked: Vec<String>,
    pub tool: Tool,
    pub hover: Hit,
    pub cursor: Cursor,
    pub editor: Option<Editor>,
    pub spot: Option<Spot>,
    pub more: BarMore,
    pub panel: Option<Panel>,
    /// The right-click menu for what the right button was last pressed on.
    pub menu: Vec<Row>,
    pub dialog: Option<Dialog>,
    pub toast: Option<Toast>,
    pub pal: Palette,
    /// Where the pointer is on the canvas.
    pub pointer: Pt,
    /// What floats over the canvas (on screen): shadows go under these.
    pub floats: Vec<Rect>,
    /// What the window has to do next.
    pub asks: Vec<Ask>,
    /// The canvas needs drawing again.
    pub redraw: bool,
    /// What's around and over the canvas needs bringing up to date.
    pub refresh: bool,
    /// The roadmap should be saved soon.
    pub save_due: bool,
    view: Pt,
    /// Show everything once the canvas has its size.
    fit_soon: bool,
    drag: Drag,
    /// The button that's down.
    down: Option<Button>,
    /// The last press, for telling a double-click.
    last_press: Option<(Instant, Pt)>,
    cam_anim: Option<CamAnim>,
    pos_anim: Option<PosAnim>,
    undo: Vec<Roadmap>,
    redo: Vec<Roadmap>,
    last_edit: (String, f64),
    toasts: u32,
}

/// The ways cards can be lined up: (name, what the button says).
pub const ALIGNS: [(&str, &str); 8] = [
    ("left", "Align left edges"),
    ("hcenter", "Align centres"),
    ("right", "Align right edges"),
    ("top", "Align top edges"),
    ("vcenter", "Align middles"),
    ("bottom", "Align bottom edges"),
    ("hspread", "Space out across"),
    ("vspread", "Space out down"),
];

/// Resizes card `it` from `start` (world units) by dragging `handle` by `dx`, `dy`:
/// the opposite edges stay put, sizes land on the 12-unit grid, and a height that comes
/// within a few units of fitting the text snaps to following it.
fn resize(it: &mut Item, handle: Handle, start: Rect, dx: f64, dy: f64) {
    let [mut x, mut y] = it.pos.unwrap_or([start.x, start.y]);
    let wide = if handle.left() {
        start.w - dx
    } else {
        start.w + dx
    };
    let wide = snap(wide).clamp(space::min_w(it), space::MAX_W);
    if it.kind == CardKind::Image && handle.sideways() && handle.upways() {
        it.width = Some(wide);
        it.height = None;
        if handle.left() {
            x = start.right() - wide;
        }
        if handle.top() {
            y = start.bottom() - space::size(it).1;
        }
        it.pos = Some([x, y]);
        return;
    }
    if handle.sideways() {
        if handle.left() {
            x = start.right() - wide;
        }
        it.width = (wide != space::CARD_W).then_some(wide);
    }
    if handle.upways() {
        let h = if handle.top() {
            start.h - dy
        } else {
            start.h + dy
        };
        let h = snap(h).clamp(space::min_h(it), space::MAX_H);
        it.height = ((h - space::auto_h(it)).abs() > 8.0).then_some(h);
        if handle.top() {
            y = start.bottom() - space::size(it).1;
        }
    }
    it.pos = Some([x, y]);
}

fn ease(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// The rectangle between two corners.
fn span((x0, y0): Pt, (x1, y1): Pt) -> Rect {
    Rect::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs())
}

/// The rectangle around all of `rects`.
fn around(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    rects.into_iter().reduce(|a, r| {
        let (x, y) = (a.x.min(r.x), a.y.min(r.y));
        Rect::new(
            x,
            y,
            a.right().max(r.right()) - x,
            a.bottom().max(r.bottom()) - y,
        )
    })
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// The colour all of `cards` have ("" is none of their own), if they have the same one.
fn common_color(cards: &[&Item]) -> Option<String> {
    let first = cards.first()?.color.clone().unwrap_or_default();
    cards
        .iter()
        .all(|c| c.color.clone().unwrap_or_default() == first)
        .then_some(first)
}

fn color_rows(now: Option<&str>, cmd: impl Fn(&'static str) -> Cmd) -> Vec<Row> {
    let mut rows = vec![choice(now == Some(""), "Default", cmd(""))];
    for (id, name, _) in crate::model::COLORS {
        rows.push(choice(now == Some(id), name, cmd(id)));
    }
    rows
}

/// A name for a file, from a roadmap's.
pub fn file_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if r#"\/:*?"<>|"#.contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let t = t.trim().trim_end_matches('.').to_string();
    if t.is_empty() { "Roadmap".into() } else { t }
}

pub fn shown_name(name: &str) -> &str {
    if name.is_empty() {
        "Untitled Roadmap"
    } else {
        name
    }
}

/// What the toolbar over the selected cards shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub count: usize,
    pub done: bool,
    pub locked: bool,
    pub titles: bool,
    pub images: bool,
    pub tickable: bool,
    /// They're one whole group.
    pub whole: bool,
    /// Their colour, when it's the same ("" for none of their own).
    pub color: Option<String>,
}

impl App {
    pub fn open(mut store: Store) -> App {
        let theme = Theme::of(&store.settings.theme);
        theme.apply();
        crate::images::set_dir(store.dir().join("images"));
        if store.roadmaps.is_empty() {
            let _ = store.put(&Roadmap::default());
        }
        let id = store
            .settings
            .last_open
            .clone()
            .filter(|id| store.get(id).is_some())
            .unwrap_or_else(|| store.roadmaps[0].id.clone());
        let mut app = App {
            store,
            doc: Roadmap::default(),
            cam: Camera::default(),
            sel: Sel::None,
            picked: vec![],
            tool: Tool::Select,
            hover: Hit::None,
            cursor: Cursor::Arrow,
            editor: None,
            spot: None,
            more: BarMore::Nothing,
            panel: None,
            menu: vec![],
            dialog: None,
            toast: None,
            pal: Palette::of(theme),
            pointer: (-1.0, -1.0),
            floats: vec![],
            asks: vec![],
            redraw: true,
            refresh: true,
            save_due: false,
            view: (1.0, 1.0),
            fit_soon: false,
            drag: Drag::default(),
            down: None,
            last_press: None,
            cam_anim: None,
            pos_anim: None,
            undo: vec![],
            redo: vec![],
            last_edit: (String::new(), 0.0),
            toasts: 0,
        };
        app.load(&id);
        app
    }

    fn changed_view(&mut self) {
        self.redraw = true;
        self.refresh = true;
    }

    // ---------- Opening, saving ----------

    /// Opens a roadmap from the store.
    fn load(&mut self, id: &str) {
        let Some(r) = self.store.get(id).cloned() else {
            return;
        };
        self.save_due = false;
        self.close_editor();
        self.spot = None;
        self.cam_anim = None;
        self.pos_anim = None;
        // A roadmap never looked at in the space opens showing all of it.
        self.fit_soon = r.camera == Camera::default();
        self.cam = r.camera;
        self.doc = r;
        self.doc.tidy_groups();
        space::place_missing(&mut self.doc);
        self.undo.clear();
        self.redo.clear();
        self.last_edit = (String::new(), 0.0);
        self.sel = Sel::None;
        self.picked.clear();
        self.hover = Hit::None;
        self.drag = Drag::default();
        self.panel = None;
        self.store.settings.last_open = Some(id.to_string());
        self.store.save_settings();
        self.changed_view();
    }

    pub fn save_now(&mut self) {
        self.save_due = false;
        let mut r = self.doc.clone();
        r.camera = self.cam;
        if let Err(e) = self.store.put(&r) {
            self.say(&format!("Couldn’t save: {e}"));
        }
    }

    // ---------- Changes and undo ----------

    /// Remembers the roadmap for undo. Edits with the same `key` close together are one
    /// step.
    fn checkpoint(&mut self, key: &str) {
        let now = now_ms();
        if !key.is_empty() && self.last_edit.0 == key && now - self.last_edit.1 < COALESCE_MS {
            self.last_edit.1 = now;
            return;
        }
        self.push_undo(self.doc.clone());
        self.last_edit = (key.to_string(), now);
    }

    fn push_undo(&mut self, r: Roadmap) {
        self.undo.push(r);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_edit = (String::new(), 0.0);
    }

    fn edit(&mut self, key: &str, f: impl FnOnce(&mut Roadmap)) {
        self.land();
        self.checkpoint(key);
        f(&mut self.doc);
        self.changed();
    }

    /// After any change to the roadmap: save soon, and bring everything up to date.
    fn changed(&mut self) {
        self.doc.updated_at = now_ms();
        self.doc.tidy_groups();
        let gone = match &self.sel {
            Sel::Item(id) => self.doc.item(id).is_none(),
            Sel::Link(a, b) => self.doc.item(b).is_none_or(|i| !i.after.contains(a)),
            _ => false,
        };
        if gone {
            self.sel = Sel::None;
        }
        self.picked.retain(|id| self.doc.item(id).is_some());
        // Cards may have gone, so what the pointer was on may not be there.
        self.hover = Hit::None;
        if self.doc.items.iter().any(|i| i.pos.is_none()) {
            space::place_missing(&mut self.doc);
        }
        self.save_due = true;
        self.changed_view();
    }

    fn step_back(&mut self, redo: bool) {
        self.close_editor();
        self.land();
        let (from, to, what) = if redo {
            (&mut self.redo, &mut self.undo, "redo")
        } else {
            (&mut self.undo, &mut self.redo, "undo")
        };
        let Some(r) = from.pop() else {
            self.say(&format!("Nothing to {what}"));
            return;
        };
        to.push(std::mem::replace(&mut self.doc, r));
        self.last_edit = (String::new(), 0.0);
        self.changed();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn say(&mut self, text: &str) {
        self.show_toast(text, false);
    }

    fn show_toast(&mut self, text: &str, undo: bool) {
        self.toasts += 1;
        self.toast = Some(Toast {
            text: text.to_string(),
            undo,
            n: self.toasts,
        });
        self.refresh = true;
    }

    // ---------- Selecting ----------

    pub fn selected_item(&self) -> Option<String> {
        match &self.sel {
            Sel::Item(id) => Some(id.clone()),
            _ => None,
        }
    }

    /// The selected cards: one, or several picked together.
    pub fn picked(&self) -> Vec<String> {
        match &self.sel {
            Sel::Item(id) if self.picked.contains(id) => self.picked.clone(),
            Sel::Item(id) => vec![id.clone()],
            _ => vec![],
        }
    }

    /// Selects these cards.
    pub fn set_picked(&mut self, ids: Vec<String>) {
        self.sel = ids.last().map_or(Sel::None, |id| Sel::Item(id.clone()));
        self.picked = ids;
        self.more = BarMore::Nothing;
        self.changed_view();
    }

    fn toggle_pick(&mut self, id: &str) {
        let mut ids = self.picked();
        match ids.iter().position(|i| i == id) {
            Some(n) => {
                ids.remove(n);
            }
            None => ids.push(id.to_string()),
        }
        self.set_picked(ids);
    }

    fn select_all(&mut self) {
        let ids = self.doc.items.iter().map(|i| i.id.clone()).collect();
        self.set_picked(ids);
    }

    pub fn select(&mut self, s: Sel) {
        // Picking one of several selected cards keeps them all; anything else starts over.
        match &s {
            Sel::Item(id) if self.picked.contains(id) => {}
            Sel::Item(id) => self.picked = vec![id.clone()],
            _ => self.picked.clear(),
        }
        if self.sel != s {
            self.more = BarMore::Nothing;
        }
        self.sel = s;
        self.changed_view();
    }

    fn picked_cards(&self) -> Vec<&Item> {
        self.picked()
            .iter()
            .filter_map(|id| self.doc.item(id))
            .collect()
    }

    /// The group whose cards are exactly the selected ones.
    fn picked_group(&self) -> Option<String> {
        let ids = self.picked();
        let g = self.doc.item(ids.first()?)?.group.clone()?;
        let all = self.doc.members(&g).count() == ids.len()
            && self.doc.members(&g).all(|i| ids.contains(&i.id));
        all.then_some(g)
    }

    /// The selected cards that can be ticked. Headings can't: one is done when its steps
    /// are.
    fn tickable(&self) -> Vec<String> {
        let plan = progress::plan(&self.doc);
        let mut ids = self.picked();
        ids.retain(|id| {
            self.doc
                .item_index(id)
                .is_some_and(|i| plan.cards[i].tickable(self.doc.items[i].kind))
        });
        ids
    }

    // ---------- Editing in place ----------

    /// Opens the editor over card `id`, bringing it into view at a readable size first.
    fn open_editor(&mut self, id: &str, select_all: bool) {
        self.close_editor();
        self.spot = None;
        self.land();
        self.unfold(id);
        let Some((r, it)) = self
            .doc
            .item(id)
            .and_then(|it| Some((space::rect(it)?, it.clone())))
        else {
            return;
        };
        self.cam_anim = None;
        let (w, h) = self.view;
        let s = self.cam.screen_rect(&r);
        if self.cam.zoom < 0.85 || s.x < 0.0 || s.y < 0.0 || s.right() > w || s.y + 120.0 > h {
            self.cam.zoom = self.cam.zoom.max(1.0);
            self.cam = self
                .cam
                .centered_on(r.x + r.w / 2.0, r.mid_y() + h * 0.1, w, h);
            self.save_due = true;
        }
        self.set_picked(vec![id.to_string()]);
        self.editor = Some(Editor {
            id: id.to_string(),
            kind: it.kind,
            title: it.title,
            body: it.notes,
            in_body: false,
        });
        self.asks.push(Ask::FocusTitle { all: select_all });
    }

    pub fn close_editor(&mut self) {
        if self.editor.take().is_some() {
            self.asks.push(Ask::FocusCanvas);
            self.changed_view();
        }
    }

    /// The text in the editor's title (or `body`) is now `text`.
    pub fn typed(&mut self, body: bool, text: &str) {
        let Some(e) = &mut self.editor else { return };
        let old = if body { &mut e.body } else { &mut e.title };
        // Windows' text boxes end lines their own way.
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        if !body {
            // Pasting into a title can bring line breaks along.
            text = text.replace('\n', " ");
        }
        if *old == text {
            return;
        }
        old.clone_from(&text);
        let id = e.id.clone();
        self.edit(&format!("inline-{body}:{id}"), |d| {
            if let Some(i) = d.item_mut(&id) {
                if body {
                    i.notes = text;
                } else {
                    i.title = text;
                }
            }
        });
    }

    /// Enter in the editor's title: done for title cards, on to the text for others.
    pub fn title_entered(&mut self) {
        match &self.editor {
            Some(e) if e.kind == CardKind::Description => self.asks.push(Ask::FocusBody),
            _ => self.close_editor(),
        }
    }

    /// Where the card being edited is on screen.
    pub fn editor_rect(&self) -> Option<Rect> {
        let it = self.doc.item(&self.editor.as_ref()?.id)?;
        Some(self.cam.screen_rect(&space::rect(it)?))
    }

    /// How the card being edited looks.
    pub fn editor_face(&self) -> Option<Face> {
        let i = self.doc.item_index(&self.editor.as_ref()?.id)?;
        let plan = progress::plan(&self.doc);
        let it = &self.doc.items[i];
        let mut f = theme::face(&self.pal, it, &plan.cards[i]);
        f.fill = space_draw::picked_fill(&self.pal, it, &f);
        Some(f)
    }

    // ---------- The toolbar over the selection ----------

    /// The toolbar for the selected cards, when it should show.
    pub fn bar(&self) -> Option<Bar> {
        let busy = self.editor.is_some()
            || self.spot.is_some()
            || !matches!(self.drag.kind, Dragging::None)
            || self.moving();
        if busy {
            return None;
        }
        self.bar_state(&self.picked_cards())
    }

    /// Where a toolbar of this size goes: just above the selected cards, or below when
    /// there's no room. None when they're out of view.
    pub fn bar_spot(&self, w: f64, h: f64) -> Option<Pt> {
        let ids = self.picked();
        let d = &self.doc;
        // Clear of the frames (and names) of groups that are selected whole.
        let frames = d.whole_groups(&ids);
        let frames = frames.iter().filter_map(|g| space::group_rect(d, &g.id));
        let cards = ids
            .iter()
            .filter_map(|id| space::shown_rect(d, d.item(id)?));
        let u = around(cards.chain(frames).map(|r| self.cam.screen_rect(&r)))?;
        let (vw, vh) = self.view;
        if u.right() <= 0.0 || u.x >= vw || u.bottom() <= 0.0 || u.y >= vh {
            return None;
        }
        let label = if self.cam.zoom >= space::LABEL_ZOOM {
            space::LABEL_H * self.cam.zoom
        } else {
            0.0
        };
        // Clear of the tools at the edges.
        let [left, top, _, bottom] = self.pal.theme.insets();
        let mut y = u.y - label - h - 10.0;
        if y < top + 8.0 {
            y = u.bottom() + 14.0;
        }
        if y + h > vh - bottom - 8.0 {
            y = top + 8.0;
        }
        let most = (vw - w - 8.0).max(left + 8.0);
        Some((u.x.clamp(left + 8.0, most).round(), y.round()))
    }

    // ---------- Animation and the camera ----------

    pub fn view_size(&self) -> Pt {
        self.view
    }

    /// Is something gliding?
    pub fn moving(&self) -> bool {
        self.cam_anim.is_some() || self.pos_anim.is_some()
    }

    /// The canvas is this big now.
    pub fn resized(&mut self, w: f64, h: f64) {
        if self.view == (w, h) || w < 2.0 || h < 2.0 {
            return;
        }
        self.view = (w, h);
        self.refresh = true;
        if self.fit_soon && w >= 100.0 {
            self.fit_soon = false;
            if let Some(b) = space::bounds(&self.doc) {
                self.cam = Camera::fit(&b, w, h);
            }
        }
    }

    /// Moves what's gliding on to where it should be by now.
    pub fn tick(&mut self) {
        let (w, h) = self.view;
        if let Some(a) = &self.cam_anim {
            let k = a.t0.elapsed().as_secs_f64() / ANIM_SECS;
            self.cam = a.from.lerp(&a.to, ease(k), w, h);
            if k >= 1.0 {
                self.cam = a.to;
                self.cam_anim = None;
                self.save_due = true;
                self.refresh = true;
            }
            self.redraw = true;
        }
        if let Some(a) = &self.pos_anim {
            let t = a.t0.elapsed().as_secs_f64() / ANIM_SECS;
            let k = ease(t);
            for (id, from, to) in &a.moves {
                if let Some(it) = self.doc.item_mut(id) {
                    it.pos = Some([
                        from[0] + (to[0] - from[0]) * k,
                        from[1] + (to[1] - from[1]) * k,
                    ]);
                }
            }
            if t >= 1.0 {
                self.pos_anim = None;
                self.changed();
            }
            self.redraw = true;
        }
    }

    /// Puts gliding cards where they're going, before anything else changes them.
    fn land(&mut self) {
        if let Some(a) = self.pos_anim.take() {
            for (id, _, to) in a.moves {
                if let Some(it) = self.doc.item_mut(&id) {
                    it.pos = Some(to);
                }
            }
            self.changed();
        }
    }

    /// Glides the camera to `to`.
    fn fly(&mut self, to: Camera) {
        self.close_editor();
        self.cam_anim = Some(CamAnim {
            t0: Instant::now(),
            from: self.cam,
            to,
        });
        self.changed_view();
    }

    fn zoom_fit(&mut self) {
        if let Some(b) = space::bounds(&self.doc) {
            self.fly(Camera::fit(&b, self.view.0, self.view.1));
        }
    }

    pub fn fly_to_item(&mut self, id: &str) {
        self.unfold(id);
        let Some(r) = self.doc.item(id).and_then(space::rect) else {
            return;
        };
        let mut c = self.cam;
        c.zoom = c.zoom.max(0.8);
        self.fly(c.centered_on(r.x + r.w / 2.0, r.mid_y(), self.view.0, self.view.1));
    }

    fn zoom_by(&mut self, f: f64, at: Option<Pt>) {
        self.close_editor();
        self.cam_anim = None;
        let (x, y) = at.unwrap_or((self.view.0 / 2.0, self.view.1 / 2.0));
        self.cam.zoom_at(self.cam.zoom * f, x, y);
        self.save_due = true;
        self.changed_view();
    }

    fn zoom_reset(&mut self) {
        let mut c = self.cam;
        c.zoom_at(1.0, self.view.0 / 2.0, self.view.1 / 2.0);
        self.fly(c);
    }

    fn pan(&mut self, dx: f64, dy: f64) {
        self.close_editor();
        self.cam_anim = None;
        self.cam.x += dx / self.cam.zoom;
        self.cam.y += dy / self.cam.zoom;
        self.save_due = true;
        self.changed_view();
    }

    /// The wheel (or two fingers on a touchpad) turned at `at`; 120 is one notch.
    pub fn wheel(&mut self, delta: i32, sideways: bool, mods: Mods, at: Pt) {
        if self.down.is_some() {
            return;
        }
        self.spot = None;
        self.pointer = at;
        let d = delta as f64;
        // A mouse's wheel turns in whole notches; a touchpad sends whatever it likes.
        let notches = delta % 120 == 0 && !sideways;
        if mods.ctrl || (notches && !mods.shift) {
            self.zoom_by(1.12f64.powf(d / 120.0), Some(at));
        } else if sideways {
            self.pan(d, 0.0);
        } else if mods.shift {
            self.pan(-d, 0.0);
        } else {
            self.pan(0.0, -d);
        }
    }

    /// Glides cards to new places (one step of undo).
    fn glide(&mut self, spots: &HashMap<String, [f64; 2]>) {
        self.land();
        self.checkpoint("");
        let moves = self
            .doc
            .items
            .iter()
            .filter_map(|it| {
                let to = *spots.get(&it.id)?;
                Some((it.id.clone(), it.pos.unwrap_or(to), to))
            })
            .collect();
        self.pos_anim = Some(PosAnim {
            t0: Instant::now(),
            moves,
        });
        self.changed_view();
    }

    /// Arranges every card in rows by how many wires lead to it, gliding them there.
    fn tidy(&mut self) {
        self.close_editor();
        self.land();
        let spots = space::tidy(&self.doc);
        let mut target = self.doc.clone();
        for it in &mut target.items {
            it.pos = spots.get(&it.id).copied().or(it.pos);
        }
        self.glide(&spots);
        if let Some(b) = space::bounds(&target) {
            self.fly(Camera::fit(&b, self.view.0, self.view.1));
        }
    }

    /// Lines the selected cards up (see `ALIGNS`). Locked cards stay where they are.
    fn align(&mut self, how: &str) {
        self.land();
        let mut cards: Vec<(String, Rect, bool)> = self
            .picked_cards()
            .into_iter()
            .filter_map(|it| Some((it.id.clone(), space::rect(it)?, it.locked)))
            .collect();
        if cards.len() < 2 {
            return;
        }
        let Some(all) = around(cards.iter().map(|c| c.1)) else {
            return;
        };
        let mut spots = HashMap::new();
        if how == "hspread" || how == "vspread" {
            let across = how == "hspread";
            let along = |r: &Rect| if across { (r.x, r.w) } else { (r.y, r.h) };
            cards.sort_by(|a, b| along(&a.1).0.total_cmp(&along(&b.1).0));
            let total: f64 = cards.iter().map(|c| along(&c.1).1).sum();
            let (mut at, room) = along(&all);
            let least = if across { space::GAP_X } else { space::GAP_Y } / 2.0;
            let gap = ((room - total) / (cards.len() - 1) as f64).max(least);
            for (id, r, locked) in &cards {
                if !locked {
                    spots.insert(id.clone(), if across { [at, r.y] } else { [r.x, at] });
                }
                at += along(r).1 + gap;
            }
        } else {
            for (id, r, _) in cards.iter().filter(|c| !c.2) {
                let p = match how {
                    "left" => [all.x, r.y],
                    "hcenter" => [all.x + (all.w - r.w) / 2.0, r.y],
                    "right" => [all.right() - r.w, r.y],
                    "top" => [r.x, all.y],
                    "vcenter" => [r.x, all.y + (all.h - r.h) / 2.0],
                    "bottom" => [r.x, all.bottom() - r.h],
                    _ => continue,
                };
                spots.insert(id.clone(), p);
            }
        }
        self.glide(&spots);
    }

    // ---------- Pointer ----------

    fn hit(&self, (x, y): Pt) -> Hit {
        let top = match &self.sel {
            Sel::Item(id) => self.doc.item_index(id),
            _ => None,
        };
        let s = &self.store.settings;
        space::hit(
            &self.doc,
            &self.cam,
            self.view,
            x,
            y,
            top,
            s.show_minimap,
            s.show_connections,
        )
    }

    /// Where the selected cards that can move are now.
    fn movable(&self) -> Vec<(String, [f64; 2])> {
        self.picked_cards()
            .into_iter()
            .filter(|c| !c.locked)
            .filter_map(|c| Some((c.id.clone(), c.pos?)))
            .collect()
    }

    /// A button went down on the canvas at `at`.
    pub fn press(&mut self, at: Pt, button: Button, mods: Mods) {
        if self.down.is_some() {
            return;
        }
        // On the card being edited, a press goes to its title or to its text.
        if button == Button::Left
            && let Some(e) = &self.editor
            && e.kind == CardKind::Description
            && self.editor_rect().is_some_and(|r| r.contains(at.0, at.1))
        {
            let body = self
                .doc
                .item(&e.id)
                .is_some_and(|it| self.in_card_body(it, at.1));
            self.asks.push(if body {
                Ask::FocusBody
            } else {
                Ask::FocusTitle { all: false }
            });
            return;
        }
        self.close_editor();
        self.spot = None;
        self.panel = None;
        self.more = BarMore::Nothing;
        self.asks.push(Ask::FocusCanvas);
        self.land();
        self.cam_anim = None;
        self.down = Some(button);
        self.pointer = at;
        if button == Button::Right {
            self.press_menu(at);
            return;
        }
        let double = button == Button::Left
            && self.last_press.take().is_some_and(|(t, p)| {
                t.elapsed().as_millis() < 500 && (p.0 - at.0).abs() + (p.1 - at.1).abs() < 6.0
            });
        if button == Button::Left && !double {
            self.last_press = Some((Instant::now(), at));
        }
        let hit = match button {
            Button::Middle => Hit::None,
            _ => self.hit(at),
        };
        self.drag = Drag {
            from: at,
            double: double.then(|| hit.clone()),
            ..Default::default()
        };
        self.drag.kind = self.grab(at, hit, button, mods.ctrl || mods.shift);
        self.aim();
        self.changed_view();
    }

    /// What dragging from `hit` does; also does what the press itself does.
    fn grab(&mut self, at: Pt, hit: Hit, button: Button, add: bool) -> Dragging {
        let pan = Dragging::Pan { cam: self.cam };
        if button == Button::Middle {
            return pan;
        }
        // The hand pans and the knife cuts wherever they start (but the minimap is
        // always the minimap).
        match self.tool {
            _ if hit == Hit::Minimap => {}
            Tool::Hand => return pan,
            Tool::Cut => return Dragging::Cut { path: vec![at] },
            Tool::Select => {}
        }
        match hit {
            Hit::Card(i, part) => {
                let it = self.doc.items[i].clone();
                let id = it.id.clone();
                match part {
                    Part::Check => {
                        let to = if it.is_done() {
                            Status::Planned
                        } else {
                            Status::Done
                        };
                        self.edit("", |d| {
                            if let Some(c) = d.item_mut(&id) {
                                c.status = to;
                            }
                        });
                        Dragging::None
                    }
                    Part::Port(side) => {
                        self.select(Sel::Item(id));
                        Dragging::Wire { from: i, side }
                    }
                    Part::Resize(handle) => {
                        let Some(start) = space::rect(&it) else {
                            return Dragging::None;
                        };
                        self.drag.base = Some(self.doc.clone());
                        self.select(Sel::Item(id.clone()));
                        Dragging::Resize { id, handle, start }
                    }
                    Part::Body if add => {
                        self.toggle_pick(&id);
                        Dragging::None
                    }
                    Part::Body => {
                        self.select(Sel::Item(id.clone()));
                        if it.locked {
                            return Dragging::Locked;
                        }
                        self.drag.base = Some(self.doc.clone());
                        Dragging::Move {
                            press: id,
                            cards: self.movable(),
                        }
                    }
                }
            }
            Hit::Wire(a, b) => {
                let id = |i: usize| self.doc.items[i].id.clone();
                let link = Sel::Link(id(a), id(b));
                self.select(link);
                Dragging::None
            }
            Hit::Group(g, true) => {
                let id = self.doc.groups[g].id.clone();
                self.fold(&id);
                Dragging::None
            }
            // A group's name: selects its cards, and moves them all.
            Hit::Group(g, false) => {
                let mut ids = if add { self.picked() } else { vec![] };
                for it in self.doc.members(&self.doc.groups[g].id) {
                    if !ids.contains(&it.id) {
                        ids.push(it.id.clone());
                    }
                }
                self.set_picked(ids);
                self.drag.base = Some(self.doc.clone());
                Dragging::Move {
                    press: String::new(),
                    cards: self.movable(),
                }
            }
            Hit::Minimap => {
                self.minimap_jump(at);
                Dragging::Minimap
            }
            // Dragging empty canvas selects the cards in a box (adding to the selection
            // with Shift or Ctrl).
            Hit::None => Dragging::Marquee {
                base: if add { self.picked() } else { vec![] },
            },
        }
    }

    fn minimap_jump(&mut self, (x, y): Pt) {
        let (w, h) = self.view;
        if let Some(m) = space::minimap(&self.doc, &self.cam, w, h, true) {
            let (wx, wy) = m.to_world(x, y);
            self.cam = self.cam.centered_on(wx, wy, w, h);
            self.save_due = true;
            self.redraw = true;
        }
    }

    /// Puts `d` in place of the roadmap while dragging, noting whether it differs from
    /// how the drag started.
    fn drag_to(&mut self, d: Roadmap) {
        if d != self.doc {
            self.drag.changed = self.drag.base.as_ref() != Some(&d);
            self.doc = d;
            self.redraw = true;
        }
    }

    /// The pointer moved over the canvas (with a button down or not).
    pub fn motion(&mut self, at: Pt) {
        self.pointer = at;
        if self.down.is_none() {
            self.aim();
            return;
        }
        let (x0, y0) = self.drag.from;
        let (dx, dy) = (at.0 - x0, at.1 - y0);
        // A click with the hand wobbling a little isn't a drag.
        let far = dx.abs() + dy.abs() >= 4.0;
        let z = self.cam.zoom;
        match std::mem::take(&mut self.drag.kind) {
            Dragging::Locked => {
                if far && !self.drag.changed {
                    self.drag.changed = true;
                    self.say("This card is locked in place");
                }
                self.drag.kind = Dragging::Locked;
            }
            Dragging::Pan { cam } => {
                self.cam.x = cam.x - dx / cam.zoom;
                self.cam.y = cam.y - dy / cam.zoom;
                self.save_due = true;
                self.redraw = true;
                self.drag.kind = Dragging::Pan { cam };
            }
            Dragging::Minimap => {
                self.minimap_jump(at);
                self.drag.kind = Dragging::Minimap;
            }
            Dragging::Cut { mut path } => {
                path.push(at);
                self.redraw = true;
                self.drag.kind = Dragging::Cut { path };
            }
            Dragging::Wire { from, side } => {
                self.hover = match self.hit(at) {
                    Hit::Card(i, _) if i != from => Hit::Card(i, Part::Body),
                    _ => Hit::None,
                };
                self.redraw = true;
                self.drag.kind = Dragging::Wire { from, side };
            }
            Dragging::Marquee { base } => {
                if far || self.drag.changed {
                    self.drag.changed = true;
                    let r = span((x0, y0), at);
                    let mut ids = base.clone();
                    for it in &self.doc.items {
                        if let Some(wr) = space::shown_rect(&self.doc, it)
                            && overlaps(&r, &self.cam.screen_rect(&wr))
                            && !ids.contains(&it.id)
                        {
                            ids.push(it.id.clone());
                        }
                    }
                    self.sel = ids.last().map_or(Sel::None, |i| Sel::Item(i.clone()));
                    self.picked = ids;
                    self.redraw = true;
                }
                self.drag.kind = Dragging::Marquee { base };
            }
            Dragging::Resize { id, handle, start } => {
                if let Some(mut d) = self.drag.base.clone() {
                    if let Some(it) = d.item_mut(&id) {
                        resize(it, handle, start, dx / z, dy / z);
                    }
                    self.drag_to(d);
                }
                self.drag.kind = Dragging::Resize { id, handle, start };
            }
            Dragging::Move { press, cards } => {
                // A click (or the press of a double-click) doesn't move anything.
                if (far || self.drag.changed)
                    && let Some(base) = &self.drag.base
                {
                    let mut d = base.clone();
                    for (id, from) in &cards {
                        if let Some(it) = d.item_mut(id) {
                            it.pos = Some([snap(from[0] + dx / z), snap(from[1] + dy / z)]);
                        }
                    }
                    space::regroup(&mut d, base, &self.picked());
                    self.drag_to(d);
                }
                self.drag.kind = Dragging::Move { press, cards };
            }
            Dragging::None => {}
        }
        self.aim();
    }

    /// The button came up, at `at`.
    pub fn release(&mut self, at: Pt) {
        let Some(button) = self.down.take() else {
            return;
        };
        self.pointer = at;
        if button == Button::Right {
            // A card's menu is opened by Windows; empty canvas gets Spotlight.
            if self.menu.is_empty() {
                self.open_spot(at, self.cam.world(at.0, at.1), None);
            }
            return;
        }
        let st = std::mem::take(&mut self.drag);
        let moved = (at.0 - st.from.0).abs() + (at.1 - st.from.1).abs() >= 4.0;
        self.changed_view();
        match st.kind {
            Dragging::Move { .. } | Dragging::Resize { .. } if st.changed => {
                if let Some(base) = st.base {
                    self.push_undo(base);
                }
                self.changed();
            }
            // A plain click on one of several selected cards selects just it.
            Dragging::Move { press, .. }
                if !moved && !press.is_empty() && self.picked().len() > 1 =>
            {
                self.set_picked(vec![press]);
            }
            // A click on empty canvas lets go of the selection (Shift- or Ctrl-click
            // keeps it).
            Dragging::Marquee { base } if !st.changed && base.is_empty() => {
                self.select(Sel::None);
            }
            Dragging::Cut { path } => self.cut_wires(&path),
            Dragging::Wire { from, side } => {
                self.hover = Hit::None;
                // Clicked the dot: add the card that comes next, out that side.
                if !moved {
                    self.add_from_port(from, side);
                } else {
                    match self.hit(at) {
                        Hit::Card(to, _) if to != from => self.connect_cards(from, to),
                        Hit::Card(..) => {}
                        _ => {
                            let id = self.doc.items.get(from).map(|i| i.id.clone());
                            self.open_spot(at, self.cam.world(at.0, at.1), id);
                        }
                    }
                }
            }
            Dragging::Pan { .. } if !moved && button == Button::Left => self.select(Sel::None),
            _ => {}
        }
        if let Some(hit) = st.double.filter(|_| !moved) {
            self.double_click(hit, at);
        }
        self.aim();
    }

    /// The pointer left the canvas.
    pub fn leave(&mut self) {
        if self.down.is_none() && self.hover != Hit::None {
            self.hover = Hit::None;
            self.changed_view();
        }
    }

    fn double_click(&mut self, hit: Hit, at: Pt) {
        if self.tool != Tool::Select {
            return;
        }
        match hit {
            Hit::Card(i, Part::Body) => {
                let Some(it) = self.doc.items.get(i).cloned() else {
                    return;
                };
                let in_body = self.in_card_body(&it, at.1);
                self.open_editor(&it.id, false);
                // Double-clicking the text under the title goes straight to it.
                if in_body {
                    self.asks.push(Ask::FocusBody);
                }
            }
            // A handle: back to the usual width, or to fitting the text, or both.
            Hit::Card(i, Part::Resize(h)) => {
                let Some(id) = self.doc.items.get(i).map(|it| it.id.clone()) else {
                    return;
                };
                self.edit("", |d| {
                    if let Some(it) = d.item_mut(&id) {
                        if h.sideways() {
                            it.width = None;
                        }
                        if h.upways() {
                            it.height = None;
                        }
                    }
                });
            }
            Hit::None => self.open_spot(at, self.cam.world(at.0, at.1), None),
            Hit::Group(_, false) => self.rename_group(),
            _ => {}
        }
    }

    /// Is screen height `y` in the text under a description card's title?
    fn in_card_body(&self, it: &Item, y: f64) -> bool {
        if it.kind != CardKind::Description {
            return false;
        }
        let Some(r) = space::rect(it) else {
            return false;
        };
        let (title_lines, _) = space::shown_lines(it);
        let title_bottom = r.y + space::body_top(it, title_lines) - space::BODY_GAP / 2.0;
        y > self.cam.sy(title_bottom)
    }

    /// Works out what's under the pointer, and the pointer's shape for it.
    fn aim(&mut self) {
        let mut hover = self.hover.clone();
        let cursor = match &self.drag.kind {
            Dragging::Move { .. } | Dragging::Pan { .. } => Cursor::Move,
            Dragging::Wire { .. } | Dragging::Cut { .. } => Cursor::Cross,
            Dragging::Resize { handle, .. } => Cursor::Resize(*handle),
            Dragging::Minimap => Cursor::Hand,
            Dragging::Locked => Cursor::No,
            Dragging::Marquee { .. } => Cursor::Arrow,
            Dragging::None => {
                hover = self.hit(self.pointer);
                match self.tool {
                    Tool::Select => {}
                    _ if hover == Hit::Minimap => {}
                    _ => hover = Hit::None,
                }
                match (self.tool, &hover) {
                    (Tool::Hand, Hit::None) => Cursor::Hand,
                    (Tool::Cut, Hit::None) => Cursor::Cross,
                    (_, Hit::Card(_, Part::Resize(h))) => Cursor::Resize(*h),
                    (_, Hit::Card(_, Part::Port(_))) => Cursor::Cross,
                    (_, Hit::Card(_, Part::Check) | Hit::Minimap | Hit::Wire(..)) => Cursor::Hand,
                    (_, Hit::Group(_, true)) => Cursor::Hand,
                    (_, Hit::Group(_, false)) => Cursor::Move,
                    _ => Cursor::Arrow,
                }
            }
        };
        if hover != self.hover {
            self.hover = hover;
            self.changed_view();
        }
        if cursor != self.cursor {
            self.cursor = cursor;
            self.refresh = true;
        }
    }

    /// What to say about what the pointer is resting on.
    pub fn tip(&self) -> Option<String> {
        if self.down.is_some() || self.spot.is_some() || self.editor.is_some() {
            return None;
        }
        let d = &self.doc;
        let title = |i: usize| d.items.get(i).map(|it| it.title.trim().to_string());
        let s = match &self.hover {
            Hit::Card(_, Part::Port(_)) => {
                "Click to add the next card, or drag to another card to connect them".into()
            }
            Hit::Card(i, Part::Check) if d.items.get(*i)?.is_done() => "Mark as not done".into(),
            Hit::Card(_, Part::Check) => "Mark as done".into(),
            Hit::Card(_, Part::Resize(_)) => {
                "Drag to resize, or double-click to fit the text again".into()
            }
            Hit::Group(g, true) if d.groups.get(*g)?.folded => "Unfold".into(),
            Hit::Group(_, true) => "Fold".into(),
            Hit::Group(_, false) => "Drag to move the group, or double-click to rename it".into(),
            Hit::Wire(a, b) => format!("{} → {}", title(*a)?, title(*b)?),
            _ => return None,
        };
        Some(s)
    }

    // ---------- Keys ----------

    /// A key pressed while the canvas has the keyboard. `key` is Windows' code for it.
    /// False when it isn't one of the canvas's.
    pub fn key(&mut self, key: u32, m: Mods) -> bool {
        const SHIFT: Mods = Mods {
            ctrl: false,
            shift: true,
        };
        let letter = char::from_u32(key).filter(char::is_ascii_uppercase);
        let cmd = match (key, letter) {
            // Space and "/".
            (0x20 | 0xBF | 0x6F, _) if !m.ctrl => return self.spot_at_pointer(),
            (_, Some('N')) if m == SHIFT => Cmd::AddNext,
            (_, Some('N')) if !m.ctrl => return self.spot_at_pointer(),
            (_, Some('V')) if !m.ctrl => Cmd::SetTool(Tool::Select),
            (_, Some('H')) if !m.ctrl => Cmd::SetTool(Tool::Hand),
            (_, Some('C')) if !m.ctrl => Cmd::SetTool(Tool::Cut),
            (_, Some('F')) if !m.ctrl => Cmd::Focus,
            (_, Some('A')) if m.ctrl => Cmd::SelectAll,
            (_, Some('C')) if m.ctrl => Cmd::Copy,
            (_, Some('X')) if m.ctrl => Cmd::Cut,
            (_, Some('V')) if m.ctrl => Cmd::Paste,
            (_, Some('D')) if m.ctrl => Cmd::Duplicate,
            (_, Some('L')) if m.ctrl => Cmd::ToggleLock,
            // Delete and Backspace.
            (0x2E | 0x08, _) => Cmd::Delete,
            (0x71, _) => Cmd::Rename,
            (0x0D, _) if self.selected_item().is_some() => Cmd::Edit,
            (0xBB | 0x6B, _) if !m.ctrl => Cmd::ZoomIn,
            (0xBD | 0x6D, _) if !m.ctrl => Cmd::ZoomOut,
            // Escape.
            (0x1B, _) => {
                if self.panel.take().is_some() {
                    self.refresh = true;
                    return true;
                }
                if self.tool != Tool::Select {
                    self.tool = Tool::Select;
                }
                self.select(Sel::None);
                self.aim();
                return true;
            }
            // The arrows.
            (0x25..=0x28, _) => {
                let step = if m.shift { 96.0 } else { 12.0 };
                let (dx, dy) =
                    [(-step, 0.0), (0.0, -step), (step, 0.0), (0.0, step)][(key - 0x25) as usize];
                self.nudge(dx, dy);
                return true;
            }
            _ => return false,
        };
        self.run(cmd);
        true
    }

    /// Moves the selected cards, or looks around when there are none.
    fn nudge(&mut self, dx: f64, dy: f64) {
        let ids = self.picked();
        if ids.is_empty() {
            self.pan(dx * 4.0, dy * 4.0);
            return;
        }
        self.edit(&format!("nudge-cards:{ids:?}"), |d| {
            for id in &ids {
                if let Some(it) = d.item_mut(id)
                    && !it.locked
                    && let Some(p) = it.pos.as_mut()
                {
                    p[0] += dx;
                    p[1] += dy;
                }
            }
        });
    }

    // ---------- Commands ----------

    pub fn run(&mut self, c: Cmd) {
        self.close_editor();
        self.spot = None;
        let panel = self.panel.take();
        self.more = BarMore::Nothing;
        self.refresh = true;
        self.asks.push(Ask::FocusCanvas);
        match c {
            Cmd::Undo => self.step_back(false),
            Cmd::Redo => self.step_back(true),
            Cmd::AddCard => {
                let at = (self.view.0 / 2.0, self.view.1 / 3.0);
                self.open_spot(at, self.cam.world(at.0, at.1), None);
            }
            Cmd::AddTitle => {
                let at = self.cam.world(self.view.0 / 2.0, self.view.1 / 3.0);
                let id = self.new_card("", CardKind::Title, at, (0.0, 24.0), None);
                self.open_editor(&id, false);
            }
            Cmd::AddNext => {
                let i = self.selected_item().and_then(|id| self.doc.item_index(&id));
                if let Some(i) = i {
                    self.add_from_port(i, Side::Bottom);
                }
            }
            Cmd::AddImage => {
                let at = self.cam.world(self.view.0 / 2.0, self.view.1 / 2.0);
                self.asks.push(Ask::PickImages { at, link: None });
            }
            Cmd::Tidy => self.tidy(),
            Cmd::Edit => {
                if let Some(id) = self.selected_item() {
                    self.open_editor(&id, false);
                }
            }
            Cmd::Rename => {
                if self.picked().len() > 1 && self.picked_group().is_some() {
                    self.rename_group();
                } else if let Some(id) = self.selected_item() {
                    self.open_editor(&id, true);
                }
            }
            Cmd::ToggleKind => self.toggle_kind(),
            Cmd::ToggleDone => self.toggle_done(),
            Cmd::ToggleLock => {
                let all = self.picked_cards().iter().all(|c| c.locked);
                self.edit_picked(|it| it.locked = !all);
            }
            Cmd::ToggleLabel => {
                let all = self.picked_cards().iter().all(|c| c.hide_label);
                self.edit_picked(|it| it.hide_label = !all);
            }
            Cmd::SetColor(c) => {
                let c = (!c.is_empty()).then(|| c.to_string());
                self.edit_picked(|it| it.color = c.clone());
            }
            Cmd::Align(how) => self.align(how),
            Cmd::Copy => {
                self.copy();
            }
            Cmd::Cut => {
                if self.copy() {
                    self.delete();
                }
            }
            Cmd::Paste => self.paste(),
            Cmd::CopyText => self.copy_text(),
            Cmd::Duplicate => self.duplicate(),
            Cmd::Delete => self.delete(),
            Cmd::SelectAll => self.select_all(),
            Cmd::BringToFront => {
                let ids = self.picked();
                self.edit("", |d| {
                    for id in &ids {
                        d.bring_to_front(id);
                    }
                });
            }
            Cmd::FitText => self.edit_picked(|it| {
                it.width = None;
                it.height = None;
            }),
            Cmd::Focus => {
                let rects = self.picked_cards();
                let rects = rects
                    .into_iter()
                    .filter_map(|it| space::shown_rect(&self.doc, it));
                match around(rects) {
                    Some(b) => self.fly(Camera::fit(&b.grow(40.0), self.view.0, self.view.1)),
                    None => self.zoom_fit(),
                }
            }
            Cmd::OpenImage => {
                let name = self.selected_item().and_then(|id| {
                    let it = self.doc.item(&id)?;
                    it.image.clone()
                });
                if let Some(p) = name.and_then(|n| crate::images::path(&n)) {
                    self.asks.push(Ask::Open(p));
                }
            }
            Cmd::ReplaceImage => {
                if let Some(id) = self.selected_item() {
                    self.asks.push(Ask::ReplaceImage(id));
                }
            }
            Cmd::InsertBetween => self.insert_between(),
            Cmd::ReverseLink => self.reverse_link(),
            Cmd::Group => self.group_picked(),
            Cmd::Ungroup => {
                if self.picked_cards().iter().any(|c| c.group.is_some()) {
                    self.edit_picked(|it| it.group = None);
                }
            }
            Cmd::RenameGroup => self.rename_group(),
            Cmd::FoldGroup => {
                if let Some(g) = self.picked_group() {
                    self.fold(&g);
                }
            }
            Cmd::SetGroupColor(c) => {
                let c = (!c.is_empty()).then(|| c.to_string());
                if let Some(g) = self.picked_group() {
                    self.edit("", |d| {
                        if let Some(g) = d.group_mut(&g) {
                            g.color = c;
                        }
                    });
                }
            }
            Cmd::SetTool(t) => {
                self.tool = t;
                self.aim();
            }
            Cmd::ZoomIn => self.zoom_by(1.2, None),
            Cmd::ZoomOut => self.zoom_by(1.0 / 1.2, None),
            Cmd::ZoomFit => self.zoom_fit(),
            Cmd::ZoomReset => self.zoom_reset(),
            Cmd::ToggleMinimap | Cmd::ToggleConnections | Cmd::ToggleNext => {
                let s = &mut self.store.settings;
                let on = match c {
                    Cmd::ToggleMinimap => &mut s.show_minimap,
                    Cmd::ToggleConnections => &mut s.show_connections,
                    _ => &mut s.show_next,
                };
                *on = !*on;
                self.store.save_settings();
                self.changed_view();
            }
            Cmd::Show(p) => {
                self.panel = (panel != Some(p)).then_some(p);
            }
            Cmd::SetTheme(t) => {
                // The themes stay open, to try another.
                self.panel = panel;
                self.set_theme(t);
            }
            Cmd::NewRoadmap => {
                self.save_now();
                let r = Roadmap::default();
                if let Err(e) = self.store.put(&r) {
                    self.say(&format!("Couldn’t save: {e}"));
                }
                self.load(&r.id);
                self.ask_roadmap_name("Name This Roadmap");
            }
            Cmd::RenameRoadmap(id) => {
                self.open_roadmap(&id);
                self.ask_roadmap_name("Rename Roadmap");
            }
            Cmd::DuplicateRoadmap(id) => {
                self.open_roadmap(&id);
                self.save_now();
                let mut r = self.doc.clone();
                r.id = uid();
                r.name = format!("{} (copy)", r.name);
                r.created_at = now_ms();
                r.updated_at = now_ms();
                r.camera = self.cam;
                let _ = self.store.put(&r);
                self.load(&r.id);
                self.say("Duplicated the roadmap");
            }
            Cmd::DeleteRoadmap(id) => self.ask_delete_roadmap(&id),
            Cmd::ExportCanvas => self.ask_save(Export::Canvas, "canvas"),
            Cmd::ExportMarkdown => self.ask_save(Export::Markdown, "md"),
            Cmd::ExportPicture => self.ask_save(Export::Picture, "png"),
            Cmd::OpenFolder => {
                let dir = self.store.dir().to_path_buf();
                self.asks.push(Ask::Open(dir));
            }
            Cmd::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Cmd::About => self.dialog = Some(Dialog::About),
        }
    }

    fn set_theme(&mut self, t: Theme) {
        // What's being edited is as big as the old theme's letters.
        self.close_editor();
        self.pal = Palette::of(t);
        t.apply();
        self.store.settings.theme = t.id().to_string();
        self.store.save_settings();
        self.changed_view();
    }

    fn ask_save(&mut self, what: Export, ext: &str) {
        self.close_editor();
        let name = format!("{}.{ext}", file_name(&self.doc.name));
        self.asks.push(Ask::Save { what, name });
    }

    /// Writes the roadmap to `path` in another form, and says how it went.
    pub fn export(&mut self, what: Export, path: &std::path::Path) {
        self.land();
        let d = &self.doc;
        let result = match what {
            Export::Canvas => crate::export::canvas(d, path),
            Export::Picture => crate::export::png(d, self.pal, path).map(|_| true),
            Export::Markdown => {
                let md = crate::export::markdown(d);
                std::fs::write(path, md)
                    .map(|_| true)
                    .map_err(|e| e.to_string())
            }
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.say(&match result {
            Ok(true) => format!("Exported “{name}”"),
            Ok(false) => format!(
                "Exported “{name}”. That folder isn’t in an Obsidian vault, so its pictures may not show"
            ),
            Err(e) => format!("Couldn’t export: {e}"),
        });
    }

    // ---------- Roadmaps ----------

    /// Opens a roadmap from the list, saving the open one first.
    pub fn open_roadmap(&mut self, id: &str) {
        if id != self.doc.id {
            self.land();
            self.save_now();
            self.load(id);
        }
    }

    fn ask_roadmap_name(&mut self, heading: &'static str) {
        self.dialog = Some(Dialog::Name {
            heading,
            text: self.doc.name.clone(),
            hint: "Untitled Roadmap",
            what: NameFor::Roadmap(self.doc.id.clone()),
        });
        self.refresh = true;
    }

    /// Asks before deleting a roadmap (the open one or another in the list).
    fn ask_delete_roadmap(&mut self, id: &str) {
        let Some(r) = (if id == self.doc.id {
            Some(&self.doc)
        } else {
            self.store.get(id)
        }) else {
            return;
        };
        self.dialog = Some(Dialog::DeleteRoadmap {
            id: id.to_string(),
            name: shown_name(&r.name).to_string(),
            body: match r.items.len() {
                0 => "This can’t be undone.".to_string(),
                1 => "Its card will be deleted too. This can’t be undone.".to_string(),
                n => format!("Its {n} cards will be deleted too. This can’t be undone."),
            },
        });
    }

    /// The text in a dialog's box changed.
    pub fn dialog_typed(&mut self, s: &str) {
        if let Some(Dialog::Name { text, .. }) = &mut self.dialog
            && text != s
        {
            *text = s.to_string();
            self.refresh = true;
        }
    }

    /// The dialog closed; `yes` when its main button was pressed.
    pub fn dialog_closed(&mut self, yes: bool) {
        self.asks.push(Ask::FocusCanvas);
        self.refresh = true;
        match self.dialog.take() {
            Some(Dialog::Name { text, what, .. }) if yes => {
                let name = text.trim().to_string();
                match what {
                    NameFor::Roadmap(id) if id == self.doc.id => self.edit("", |d| d.name = name),
                    NameFor::Group(id) => self.edit("", |d| {
                        if let Some(g) = d.group_mut(&id) {
                            g.name = name;
                        }
                    }),
                    NameFor::Roadmap(_) => {}
                }
            }
            // Deleting the open one opens the next; deleting the last leaves a new,
            // empty one.
            Some(Dialog::DeleteRoadmap { id, name, .. }) if yes => {
                self.store.delete(&id);
                if id == self.doc.id {
                    if self.store.roadmaps.is_empty() {
                        let _ = self.store.put(&Roadmap::default());
                    }
                    let next = self.store.roadmaps[0].id.clone();
                    self.load(&next);
                }
                self.say(&format!("Deleted “{name}”"));
            }
            _ => {}
        }
    }

    // ---------- Menus ----------

    /// The right button went down: selects what's there, and works out its menu.
    fn press_menu(&mut self, at: Pt) {
        self.menu = match self.hit(at) {
            Hit::Card(i, _) => {
                let id = self.doc.items[i].id.clone();
                if !self.picked().contains(&id) {
                    self.select(Sel::Item(id));
                }
                self.card_menu()
            }
            Hit::Wire(a, b) => {
                let id = |i: usize| self.doc.items[i].id.clone();
                let link = Sel::Link(id(a), id(b));
                self.select(link);
                vec![
                    row("Insert card between", Cmd::InsertBetween),
                    row("Reverse direction", Cmd::ReverseLink),
                    Row::Line,
                    row("Delete connection", Cmd::Delete),
                ]
            }
            Hit::Group(g, _) => {
                let g = self.doc.groups[g].clone();
                let ids: Vec<String> = self.doc.members(&g.id).map(|i| i.id.clone()).collect();
                let n = ids.len();
                self.set_picked(ids);
                vec![
                    row("Rename group…", Cmd::RenameGroup),
                    row(if g.folded { "Unfold" } else { "Fold" }, Cmd::FoldGroup),
                    Row::Sub(
                        "Colour".into(),
                        color_rows(Some(g.color.as_deref().unwrap_or("")), Cmd::SetGroupColor),
                    ),
                    Row::Line,
                    row("Ungroup", Cmd::Ungroup),
                    row(
                        if n == 1 {
                            "Delete group and its card".to_string()
                        } else {
                            format!("Delete group and {n} cards")
                        },
                        Cmd::Delete,
                    ),
                ]
            }
            _ => vec![],
        };
        self.changed_view();
    }

    /// The menu for the selected cards.
    pub fn card_menu(&self) -> Vec<Row> {
        let cards = self.picked_cards();
        let Some(b) = self.bar_state(&cards) else {
            return vec![];
        };
        let (n, many) = (b.count, b.count > 1);
        let s = if many { "s" } else { "" };
        let mut rows = vec![];
        if !many {
            if b.images {
                rows.push(row("Open picture", Cmd::OpenImage));
                rows.push(row("Replace picture…", Cmd::ReplaceImage));
            } else {
                rows.push(row("Edit", Cmd::Edit));
            }
            rows.push(row("Rename", Cmd::Rename));
            rows.push(row("Add connected card", Cmd::AddNext));
        }
        if b.tickable {
            let label = match (b.done, many) {
                (true, false) => "Mark as not done",
                (false, false) => "Mark as done",
                (true, true) => "Mark all as not done",
                (false, true) => "Mark all as done",
            };
            rows.push(row(label, Cmd::ToggleDone));
        }
        if !rows.is_empty() {
            rows.push(Row::Line);
        }
        if !b.images {
            let to = if b.titles { "description" } else { "title" };
            rows.push(row(format!("Turn into {to} card{s}"), Cmd::ToggleKind));
        }
        rows.push(Row::Sub(
            "Colour".into(),
            color_rows(b.color.as_deref(), Cmd::SetColor),
        ));
        if many {
            let ways = ALIGNS.iter().map(|(how, tip)| row(*tip, Cmd::Align(how)));
            rows.push(Row::Sub("Line up".into(), ways.collect()));
        }
        if b.whole {
            rows.push(row("Rename group…", Cmd::RenameGroup));
        } else {
            rows.push(row("Group", Cmd::Group));
        }
        if cards.iter().any(|c| c.group.is_some()) {
            rows.push(row("Take out of group", Cmd::Ungroup));
        }
        let hidden = cards.iter().all(|c| c.hide_label);
        rows.push(Row::Sub(
            "Options".into(),
            vec![
                row("Zoom to it", Cmd::Focus),
                row(
                    if b.locked { "Unlock" } else { "Lock in place" },
                    Cmd::ToggleLock,
                ),
                row(
                    format!("{} label{s}", if hidden { "Show" } else { "Hide" }),
                    Cmd::ToggleLabel,
                ),
                row("Bring to front", Cmd::BringToFront),
                row("Fit to text", Cmd::FitText),
            ],
        ));
        rows.push(Row::Line);
        rows.push(row("Cut", Cmd::Cut));
        rows.push(row("Copy", Cmd::Copy));
        rows.push(row("Copy as text", Cmd::CopyText));
        rows.push(row("Duplicate", Cmd::Duplicate));
        rows.push(Row::Line);
        rows.push(row(
            if many {
                format!("Delete {n} cards")
            } else {
                "Delete".into()
            },
            Cmd::Delete,
        ));
        rows
    }

    /// The main menu, for the button in the title bar.
    pub fn main_menu(&self) -> Vec<Row> {
        let id = || self.doc.id.clone();
        vec![
            row("New roadmap…", Cmd::NewRoadmap),
            row("Rename roadmap…", Cmd::RenameRoadmap(id())),
            row("Duplicate roadmap", Cmd::DuplicateRoadmap(id())),
            row("Delete roadmap…", Cmd::DeleteRoadmap(id())),
            Row::Line,
            row("Export to Obsidian Canvas…", Cmd::ExportCanvas),
            row("Export as Markdown…", Cmd::ExportMarkdown),
            row("Export as picture…", Cmd::ExportPicture),
            Row::Line,
            row("Tidy up", Cmd::Tidy),
            Row::Sub(
                "Theme".into(),
                Theme::ALL
                    .map(|t| choice(t == self.pal.theme, t.name(), Cmd::SetTheme(t)))
                    .into(),
            ),
            Row::Line,
            row("Open data folder", Cmd::OpenFolder),
            row("Keyboard shortcuts", Cmd::Shortcuts),
            row("About Roadmap", Cmd::About),
        ]
    }

    /// The menu of the zoom button.
    pub fn view_menu(&self) -> Vec<Row> {
        let s = &self.store.settings;
        vec![
            row("Zoom to fit", Cmd::ZoomFit),
            row("Zoom to 100%", Cmd::ZoomReset),
            row("Zoom to selection", Cmd::Focus),
            Row::Line,
            choice(s.show_minimap, "Overview map", Cmd::ToggleMinimap),
            choice(s.show_connections, "Connections", Cmd::ToggleConnections),
            choice(s.show_next, "What’s up next", Cmd::ToggleNext),
        ]
    }

    fn bar_state(&self, cards: &[&Item]) -> Option<Bar> {
        if cards.is_empty() {
            return None;
        }
        let words = || cards.iter().filter(|c| c.kind != CardKind::Image);
        Some(Bar {
            count: cards.len(),
            done: cards.iter().all(|c| c.is_done()),
            locked: cards.iter().all(|c| c.locked),
            titles: words().all(|c| c.kind == CardKind::Title),
            images: words().next().is_none(),
            tickable: !self.tickable().is_empty(),
            whole: self.picked_group().is_some(),
            color: common_color(cards),
        })
    }

    // ---------- Commands on the selected cards ----------

    /// Changes every selected card with `f`, as one step of undo.
    fn edit_picked(&mut self, f: impl Fn(&mut Item)) {
        let ids = self.picked();
        if ids.is_empty() {
            return;
        }
        self.edit("", |d| {
            for id in &ids {
                if let Some(it) = d.item_mut(id) {
                    f(it);
                }
            }
        });
    }

    /// Title cards become description cards and back (all of them, when several).
    fn toggle_kind(&mut self) {
        let to = if self
            .picked_cards()
            .iter()
            .all(|c| c.kind != CardKind::Description)
        {
            CardKind::Description
        } else {
            CardKind::Title
        };
        self.edit_picked(|it| {
            if it.kind != CardKind::Image {
                it.kind = to;
            }
        });
    }

    /// Ticks the selected cards, or unticks them when they all are.
    fn toggle_done(&mut self) {
        let ids = self.tickable();
        if ids.is_empty() {
            return;
        }
        self.edit("", |d| {
            let all = ids.iter().filter_map(|id| d.item(id)).all(Item::is_done);
            let to = if all { Status::Planned } else { Status::Done };
            for id in &ids {
                if let Some(it) = d.item_mut(id) {
                    it.status = to;
                }
            }
        });
    }

    fn delete(&mut self) {
        let ids = self.picked();
        match self.sel.clone() {
            Sel::Item(_) if ids.len() > 1 => {
                self.edit("", |d| {
                    for id in &ids {
                        d.remove_item(id);
                    }
                });
                self.show_toast(&format!("Deleted {} cards", ids.len()), true);
            }
            Sel::Item(id) => {
                let title = self.doc.item(&id).map(|i| i.title.trim().to_string());
                self.edit("", |d| d.remove_item(&id));
                let what = match title.filter(|t| !t.is_empty()) {
                    Some(t) => format!("Deleted “{t}”"),
                    None => "Deleted the card".to_string(),
                };
                self.show_toast(&what, true);
            }
            Sel::Link(a, b) => {
                self.edit("", |d| d.unlink(&a, &b));
                self.show_toast("Deleted the connection", true);
            }
            _ => {}
        }
    }

    fn duplicate(&mut self) {
        let ids = self.picked();
        if ids.is_empty() {
            return;
        }
        // Copies of them all, keeping the wires between them.
        let cards: Vec<Item> = self.picked_cards().into_iter().cloned().collect();
        self.land();
        self.checkpoint("");
        let new = if let [id] = &ids[..] {
            self.doc.duplicate_item(id).into_iter().collect()
        } else {
            let groups = self.doc.whole_groups(&ids);
            self.doc.add_copies(&cards, &groups, [36.0, 36.0], false)
        };
        self.changed();
        self.set_picked(new);
    }

    // ---------- Groups ----------

    /// Puts the selected cards in a new group, and asks for its name.
    fn group_picked(&mut self) {
        let ids = self.picked();
        if ids.is_empty() {
            return;
        }
        if self.picked_group().is_none() {
            self.edit("", |d| {
                d.add_group("New Group", &ids);
            });
        }
        self.rename_group();
    }

    fn fold(&mut self, id: &str) {
        self.edit("", |d| {
            if let Some(g) = d.group_mut(id) {
                g.folded = !g.folded;
            }
        });
    }

    /// Opens the folded group card `id` is in, so it can be seen.
    fn unfold(&mut self, id: &str) {
        let group = self
            .doc
            .item(id)
            .filter(|it| self.doc.is_folded(it))
            .and_then(|it| it.group.clone());
        if let Some(g) = group {
            self.fold(&g);
        }
    }

    /// Asks for a new name for the selected group.
    fn rename_group(&mut self) {
        let Some(id) = self.picked_group() else {
            return;
        };
        self.dialog = Some(Dialog::Name {
            heading: "Name This Group",
            text: self
                .doc
                .group(&id)
                .map(|g| g.name.clone())
                .unwrap_or_default(),
            hint: "Group",
            what: NameFor::Group(id),
        });
        self.refresh = true;
    }

    // ---------- Copying and pasting ----------

    fn copy(&mut self) -> bool {
        let cards = self.picked_cards();
        let n = cards.len();
        if n == 0 {
            return false;
        }
        let groups = self.doc.whole_groups(&self.picked());
        let json = serde_json::json!({ CLIP_KEY: cards, CLIP_GROUPS: groups }).to_string();
        self.put_text(
            &json,
            &if n == 1 {
                "Copied the card".to_string()
            } else {
                format!("Copied {n} cards")
            },
        )
    }

    /// The selected cards as plain text: each title, then its text.
    fn copy_text(&mut self) {
        let text = self
            .picked_cards()
            .into_iter()
            .map(|c| {
                format!("{}\n{}", c.title.trim(), c.notes.trim())
                    .trim()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        if !text.is_empty() {
            self.put_text(&text, "Copied as text");
        }
    }

    fn put_text(&mut self, text: &str, done: &str) -> bool {
        match clip::set_text(text) {
            Ok(()) => self.say(done),
            Err(e) => {
                self.say(&format!("Couldn’t copy: {e}"));
                return false;
            }
        }
        true
    }

    /// Pastes cards, pictures, picture files, or plain text as a new card, at the
    /// pointer.
    fn paste(&mut self) {
        let (px, py) = self.pointer_or_middle();
        let at = self.cam.world(px, py);
        match clip::get() {
            Clip::Files(files) => self.add_images(&files, at, None),
            Clip::Picture(w, h, px) => match crate::images::save_pixels(w, h, px) {
                Some(img) => {
                    self.new_image("", img, at, (24.0, 24.0), None);
                }
                None => self.say("Couldn’t read that picture"),
            },
            Clip::Text(t) => self.paste_text(&t, at),
            Clip::Nothing => self.say("There’s nothing to paste"),
        }
    }

    fn paste_text(&mut self, text: &str, at: Pt) {
        let clip = serde_json::from_str::<serde_json::Value>(text).ok();
        let part = |key: &str| clip.as_ref().and_then(|v| v.get(key).cloned());
        let cards: Option<Vec<Item>> = part(CLIP_KEY).and_then(|v| serde_json::from_value(v).ok());
        let groups: Vec<Group> = part(CLIP_GROUPS)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        if let Some(cards) = cards.filter(|c| !c.is_empty()) {
            let least = |k: usize| {
                let at = cards.iter().filter_map(|c| c.pos).map(|p| p[k]);
                at.reduce(f64::min)
            };
            let offset = match (least(0), least(1)) {
                (Some(x), Some(y)) => [snap(at.0 - x), snap(at.1 - y)],
                _ => [0.0, 0.0],
            };
            self.land();
            self.checkpoint("");
            let ids = self.doc.add_copies(&cards, &groups, offset, false);
            self.changed();
            self.set_picked(ids);
            return;
        }
        let text = text.trim();
        if text.is_empty() {
            self.say("There’s nothing to paste");
            return;
        }
        let path = PathBuf::from(text.trim_matches('"'));
        if !text.contains('\n') && crate::images::looks_like_image(&path) && path.is_file() {
            self.add_images(&[path], at, None);
            return;
        }
        let (title, notes) = text.split_once('\n').unwrap_or((text, ""));
        let item = Item {
            title: title.trim().chars().take(140).collect(),
            notes: notes.trim().replace("\r\n", "\n"),
            kind: CardKind::Description,
            ..Default::default()
        };
        self.place_card(item, at, (0.0, 24.0), None);
    }

    /// Image cards for picture files, side by side from `at` (world units), the first
    /// wired after `link`. Files that can't be shown are left out.
    pub fn add_images(&mut self, files: &[PathBuf], at: Pt, mut link: Option<String>) {
        let mut ids: Vec<String> = vec![];
        let mut x = at.0;
        for f in files {
            let Some(img) = crate::images::import_file(f) else {
                continue;
            };
            let title = f.file_stem().unwrap_or_default().to_string_lossy();
            let id = self.new_image(&title, img, (x, at.1), (24.0, 0.0), link.take());
            if let Some(r) = self.doc.item(&id).and_then(space::rect) {
                x = r.right() + space::GAP_X + space::CARD_W / 2.0;
            }
            ids.push(id);
        }
        let skipped = files.len() - ids.len();
        if !ids.is_empty() {
            self.set_picked(ids);
        }
        if skipped > 0 {
            let kinds = "(PNG, JPEG, TIFF, GIF, WebP or BMP)";
            self.say(&if skipped == 1 {
                format!("That file isn’t a picture Roadmap can show {kinds}")
            } else {
                format!("{skipped} files aren’t pictures Roadmap can show {kinds}")
            });
        }
    }

    /// Swaps card `id`'s picture for the one in file `path`.
    pub fn replace_image(&mut self, id: &str, path: &std::path::Path) {
        let Some((name, aspect)) = crate::images::import_file(path) else {
            self.say("That file isn’t a picture Roadmap can show");
            return;
        };
        self.edit("", |d| {
            if let Some(it) = d.item_mut(id) {
                it.image = Some(name);
                it.aspect = Some(aspect);
                it.height = None;
            }
        });
    }

    // ---------- Wires ----------

    /// Wires card `a` to card `b` (b comes after a).
    fn connect_cards(&mut self, a: usize, b: usize) {
        let id = |i: usize| self.doc.items.get(i).map(|x| x.id.clone());
        let (Some(a), Some(b)) = (id(a), id(b)) else {
            return;
        };
        match self.doc.clone().link(&a, &b) {
            Err(LinkError::Loop) => self.say("That would make a loop"),
            Err(LinkError::Exists) => self.say("These are connected already"),
            Err(LinkError::Same) => {}
            Ok(()) => self.edit("", |d| {
                let _ = d.link(&a, &b);
            }),
        }
    }

    /// Removes every wire the line through `path` (screen points) crosses.
    fn cut_wires(&mut self, path: &[Pt]) {
        let crosses = |a: Pt, b: Pt, c: Pt, d: Pt| {
            let side = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
            side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
        };
        let d = &self.doc;
        let mut cut = d.links();
        cut.retain(|(a, b)| {
            let (Some(x), Some(y)) = (d.item(a), d.item(b)) else {
                return false;
            };
            let Some((w, _, _)) = space::link_wire(d, x, y, &self.cam) else {
                return false;
            };
            let pts: Vec<Pt> = (0..=24)
                .map(|k| space::bezier(&w, k as f64 / 24.0))
                .collect();
            pts.windows(2)
                .any(|s| path.windows(2).any(|c| crosses(s[0], s[1], c[0], c[1])))
        });
        if cut.is_empty() {
            return;
        }
        self.edit("", |d| {
            for (a, b) in &cut {
                d.unlink(a, b);
            }
        });
        let what = match cut.len() {
            1 => "Cut a connection".to_string(),
            n => format!("Cut {n} connections"),
        };
        self.show_toast(&what, true);
    }

    /// A new card on the selected wire, between the two cards it joins.
    fn insert_between(&mut self) {
        let Sel::Link(a, b) = self.sel.clone() else {
            return;
        };
        let rect = |id: &str| self.doc.item(id).and_then(space::rect);
        let (Some(ra), Some(rb)) = (rect(&a), rect(&b)) else {
            return;
        };
        let at = (
            (ra.x + ra.w / 2.0 + rb.x + rb.w / 2.0) / 2.0,
            (ra.mid_y() + rb.mid_y()) / 2.0,
        );
        let id = self.new_card("", CardKind::Description, at, (24.0, 0.0), Some(a.clone()));
        self.doc.unlink(&a, &b);
        let _ = self.doc.link(&id, &b);
        self.changed();
        self.open_editor(&id, false);
    }

    /// The selected wire the other way round.
    fn reverse_link(&mut self) {
        let Sel::Link(a, b) = self.sel.clone() else {
            return;
        };
        let mut test = self.doc.clone();
        test.unlink(&a, &b);
        match test.link(&b, &a) {
            Err(LinkError::Loop) => self.say("That would make a loop"),
            Err(_) => {}
            Ok(()) => {
                self.edit("", |d| {
                    d.unlink(&a, &b);
                    let _ = d.link(&b, &a);
                });
                self.select(Sel::Link(b, a));
            }
        }
    }

    // ---------- Spotlight ----------

    fn pointer_or_middle(&self) -> Pt {
        let ((x, y), (w, h)) = (self.pointer, self.view);
        if x > 0.0 && y > 0.0 && x < w && y < h {
            (x, y)
        } else {
            (w / 2.0, h / 2.0)
        }
    }

    fn spot_at_pointer(&mut self) -> bool {
        let at = self.pointer_or_middle();
        self.open_spot(at, self.cam.world(at.0, at.1), None);
        true
    }

    /// Spotlight pointing at `at` on screen; a new card goes at world point `world`.
    fn open_spot(&mut self, at: Pt, world: Pt, link: Option<String>) {
        self.close_editor();
        self.more = BarMore::Nothing;
        self.spot = Some(Spot {
            at,
            text: String::new(),
            rows: vec![],
            on: 0,
            world,
            link,
            step: (0.0, 24.0),
        });
        self.fill_spot();
        self.asks.push(Ask::FocusSpot);
        self.changed_view();
    }

    pub fn close_spot(&mut self) {
        if self.spot.take().is_some() {
            self.asks.push(Ask::FocusCanvas);
            self.changed_view();
        }
    }

    pub fn spot_typed(&mut self, s: &str) {
        if let Some(spot) = &mut self.spot
            && spot.text != s
        {
            spot.text = s.to_string();
            spot.on = 0;
            self.fill_spot();
            self.changed_view();
        }
    }

    /// Up and down in Spotlight's list.
    pub fn spot_move(&mut self, by: isize) {
        if let Some(s) = &mut self.spot {
            s.on = (s.on as isize + by).clamp(0, s.rows.len() as isize - 1) as usize;
            self.refresh = true;
        }
    }

    fn fill_spot(&mut self) {
        let Some(s) = &self.spot else { return };
        let q = s.text.trim().to_string();
        let ql = q.to_lowercase();
        let quoted = |kind: &str| {
            if q.is_empty() {
                kind.to_string()
            } else {
                format!("{kind} “{q}”")
            }
        };
        let add = |icon, title, sub: &str, action| SpotRow {
            section: "Add",
            icon,
            title,
            sub: sub.to_string(),
            keys: "",
            action,
        };
        let mut rows = vec![
            add(
                "\u{E8D2}",
                quoted("Title card"),
                "A big heading",
                SpotAction::New(CardKind::Title),
            ),
            add(
                "\u{E8A4}",
                quoted("Description card"),
                "A title with text under it",
                SpotAction::New(CardKind::Description),
            ),
            add(
                "\u{E8B9}",
                "Picture…".to_string(),
                "From your files, or paste or drop one",
                SpotAction::Do(Cmd::AddImage),
            ),
        ];
        let found = self.doc.items.iter().filter(|i| {
            Some(&i.id) != s.link.as_ref()
                && !ql.is_empty()
                && (i.title.to_lowercase().contains(&ql) || i.notes.to_lowercase().contains(&ql))
        });
        for it in found.take(8) {
            let id = it.id.clone();
            let (section, icon, action) = if s.link.is_some() {
                ("Connect to", "\u{E71B}", SpotAction::Connect(id))
            } else {
                ("Go to", "\u{E721}", SpotAction::Goto(id))
            };
            rows.push(SpotRow {
                section,
                icon,
                title: it.title.trim().replace('\n', " "),
                sub: format!("{} card", it.kind.label()),
                keys: "",
                action,
            });
        }
        if s.link.is_none() {
            let any = !self.doc.items.is_empty();
            for (icon, title, keys, cmd, shown) in [
                ("\u{E77F}", "Paste", "Ctrl+V", Cmd::Paste, true),
                ("\u{E8B3}", "Select all", "Ctrl+A", Cmd::SelectAll, any),
                ("\u{F0E2}", "Tidy up", "Ctrl+Shift+T", Cmd::Tidy, any),
                ("\u{E9A6}", "Zoom to fit", "Ctrl+0", Cmd::ZoomFit, any),
            ] {
                if shown && title.to_lowercase().contains(&ql) {
                    rows.push(SpotRow {
                        section: "Actions",
                        icon,
                        title: title.to_string(),
                        sub: String::new(),
                        keys,
                        action: SpotAction::Do(cmd),
                    });
                }
            }
        }
        if let Some(s) = &mut self.spot {
            s.on = s.on.min(rows.len() - 1);
            s.rows = rows;
        }
    }

    /// Does row `n` of Spotlight.
    pub fn spot_run(&mut self, n: usize) {
        let Some(s) = self.spot.clone() else { return };
        let Some(r) = s.rows.get(n) else { return };
        self.close_spot();
        match r.action.clone() {
            SpotAction::New(kind) => {
                let q = s.text.trim();
                let id = self.new_card(q, kind, s.world, s.step, s.link);
                // Straight into typing: the title when it's empty, else the text.
                self.open_editor(&id, false);
                if !q.is_empty() && kind == CardKind::Description {
                    self.asks.push(Ask::FocusBody);
                }
            }
            SpotAction::Goto(id) => {
                self.select(Sel::Item(id.clone()));
                self.fly_to_item(&id);
            }
            SpotAction::Connect(id) => {
                let from = s.link.and_then(|l| self.doc.item_index(&l));
                if let (Some(a), Some(b)) = (from, self.doc.item_index(&id)) {
                    self.connect_cards(a, b);
                }
            }
            SpotAction::Do(Cmd::AddImage) => self.asks.push(Ask::PickImages {
                at: s.world,
                link: s.link,
            }),
            SpotAction::Do(Cmd::Paste) => {
                self.pointer = s.at;
                self.run(Cmd::Paste);
            }
            SpotAction::Do(c) => self.run(c),
        }
    }

    /// Spotlight for a new card out from card `i`'s `side`, wired after it.
    fn add_from_port(&mut self, i: usize, side: Side) {
        let Some((r, id)) = self
            .doc
            .items
            .get(i)
            .and_then(|it| Some((space::rect(it)?, it.id.clone())))
        else {
            return;
        };
        let (nx, ny) = side.normal();
        let (px, py) = space::port(&r, side);
        let (w, h) = (space::CARD_W, 90.0);
        let gap = if ny != 0.0 {
            space::GAP_Y
        } else {
            space::GAP_X
        };
        let (cx, cy) = (px + nx * (gap + w / 2.0), py + ny * (gap + h / 2.0));
        let (vw, vh) = self.view;
        let at = (
            self.cam.sx(cx).clamp(40.0, (vw - 40.0).max(40.0)),
            self.cam.sy(cy).clamp(40.0, (vh - 40.0).max(40.0)),
        );
        self.open_spot(at, (cx, cy), Some(id));
        // Cards above or below stay in their row, looking sideways for room.
        if ny != 0.0
            && let Some(s) = &mut self.spot
        {
            s.step = (24.0, 0.0);
        }
    }

    // ---------- New cards ----------

    /// A new card centred on world point `at`, wired after card `link` if given (one step
    /// of undo), and selected. Returns its id.
    fn new_card(
        &mut self,
        title: &str,
        kind: CardKind,
        at: Pt,
        step: Pt,
        link: Option<String>,
    ) -> String {
        let item = Item {
            title: title.to_string(),
            kind,
            ..Default::default()
        };
        self.place_card(item, at, step, link)
    }

    /// A new image card showing picture `name` of shape `aspect` (see `new_card`).
    fn new_image(
        &mut self,
        title: &str,
        (name, aspect): (String, f64),
        at: Pt,
        step: Pt,
        link: Option<String>,
    ) -> String {
        // Wide pictures start wider, tall ones narrower, at about the same area.
        let width = (space::CARD_W * (0.75 / aspect).sqrt()).clamp(180.0, 480.0);
        let item = Item {
            title: title.to_string(),
            kind: CardKind::Image,
            image: Some(name),
            aspect: Some(aspect),
            width: Some(snap(width)),
            ..Default::default()
        };
        self.place_card(item, at, step, link)
    }

    /// Puts `item` centred on world point `wx`, `wy` (or the nearest free spot along
    /// `step`), in the colour of card `link` and wired after it.
    fn place_card(
        &mut self,
        mut item: Item,
        (wx, wy): Pt,
        step: Pt,
        link: Option<String>,
    ) -> String {
        self.land();
        self.checkpoint("");
        let d = &mut self.doc;
        let from = link.as_ref().and_then(|l| d.item(l));
        // A card added from another takes its colour.
        item.color = from.and_then(|s| s.color.clone());
        // It joins that card's group, or the one whose frame it's added in.
        item.group = from.and_then(|s| s.group.clone()).or_else(|| {
            d.groups
                .iter()
                .filter(|g| !g.folded)
                .find(|g| space::group_rect(d, &g.id).is_some_and(|f| f.contains(wx, wy)))
                .map(|g| g.id.clone())
        });
        if let Some(g) = item.group.clone().and_then(|g| d.group_mut(&g)) {
            g.folded = false;
        }
        let (w, h) = space::size(&item);
        item.pos = Some(space::free_spot(
            d,
            wx - w / 2.0,
            wy - h / 2.0,
            (w, h),
            &item.id,
            item.group.as_deref(),
            step,
        ));
        let id = d.add_item(item);
        if let Some(src) = &link {
            let _ = d.link(src, &id);
        }
        self.changed();
        self.set_picked(vec![id.clone()]);
        id
    }

    // ---------- Drawing ----------

    pub fn paint(&self, g: &Gfx) {
        let none = vec![];
        let (wiring, marquee) = match self.drag.kind {
            Dragging::Wire { from, side } => {
                (Some((from, side, self.pointer.0, self.pointer.1)), None)
            }
            Dragging::Marquee { .. } if self.drag.changed => {
                (None, Some(span(self.drag.from, self.pointer)))
            }
            _ => (None, None),
        };
        let s = &self.store.settings;
        space_draw::paint(
            g,
            &SpaceScene {
                doc: &self.doc,
                plan: &progress::plan(&self.doc),
                show_next: s.show_next,
                cam: &self.cam,
                sel: &self.sel,
                picked: &self.picked(),
                hover: &self.hover,
                wiring,
                marquee,
                resizing: match &self.drag.kind {
                    Dragging::Resize { id, .. } => self.doc.item_index(id),
                    _ => None,
                },
                cut: match &self.drag.kind {
                    Dragging::Cut { path } => path,
                    _ => &none,
                },
                connections: s.show_connections,
                editing: self.editor.as_ref().map(|e| (e.id.as_str(), e.in_body)),
                floats: &self.floats,
                pal: self.pal,
                width: self.view.0,
                height: self.view.1,
                still: false,
                minimap: s.show_minimap,
                map_held: matches!(self.drag.kind, Dragging::Minimap),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO: Mods = Mods {
        ctrl: false,
        shift: false,
    };
    const SHIFT: Mods = Mods {
        ctrl: false,
        shift: true,
    };
    const CTRL: Mods = Mods {
        ctrl: true,
        shift: false,
    };

    /// Three cards (a, then b after it, and c on its own) seen at 100%, in a folder of
    /// its own that goes when the test ends.
    struct Test {
        app: App,
        dir: PathBuf,
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl std::ops::Deref for Test {
        type Target = App;
        fn deref(&self) -> &App {
            &self.app
        }
    }

    impl std::ops::DerefMut for Test {
        fn deref_mut(&mut self) -> &mut App {
            &mut self.app
        }
    }

    fn test() -> Test {
        let dir = std::env::temp_dir().join(format!("roadmap-test-{}", uid()));
        let mut app = App::open(Store::open_in(dir.clone()));
        app.resized(1200.0, 900.0);
        app.doc.items.clear();
        app.doc.groups.clear();
        for (id, x, y) in [("a", 60.0, 60.0), ("b", 60.0, 360.0), ("c", 480.0, 60.0)] {
            app.doc.items.push(Item {
                id: id.into(),
                title: id.to_uppercase(),
                kind: CardKind::Description,
                pos: Some([x, y]),
                ..Default::default()
            });
        }
        app.doc.link("a", "b").unwrap();
        app.cam = Camera {
            zoom: 1.0,
            x: 0.0,
            y: 0.0,
        };
        Test { app, dir }
    }

    impl Test {
        fn drag(&mut self, from: Pt, to: Pt, m: Mods) {
            self.press(from, Button::Left, m);
            self.motion(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
            self.motion(to);
            self.release(to);
            // So the next press isn't taken for a double-click.
            self.last_press = None;
        }
        fn click(&mut self, at: Pt, m: Mods) {
            self.drag(at, at, m);
        }
        fn pos(&self, id: &str) -> [f64; 2] {
            self.doc.item(id).unwrap().pos.unwrap()
        }
        /// The middle of card `id` on screen.
        fn mid(&self, id: &str) -> Pt {
            let r = space::rect(self.doc.item(id).unwrap()).unwrap();
            let r = self.cam.screen_rect(&r);
            (r.x + r.w / 2.0, r.mid_y())
        }
        fn port(&self, id: &str, side: Side) -> Pt {
            let r = space::rect(self.doc.item(id).unwrap()).unwrap();
            space::port(&self.cam.screen_rect(&r), side)
        }
    }

    #[test]
    fn dragging_moves_cards_and_undo_puts_them_back() {
        let mut t = test();
        let m = t.mid("a");
        t.drag(m, (m.0 + 101.0, m.1 + 50.0), NO);
        assert_eq!(t.pos("a"), [156.0, 108.0]);
        assert_eq!(t.picked(), ["a"]);
        assert!(t.save_due);
        t.run(Cmd::Undo);
        assert_eq!(t.pos("a"), [60.0, 60.0]);
        t.run(Cmd::Redo);
        assert_eq!(t.pos("a"), [156.0, 108.0]);
        // A wobbly click moves nothing.
        let m = t.mid("c");
        t.drag(m, (m.0 + 2.0, m.1), NO);
        assert_eq!(t.pos("c"), [480.0, 60.0]);
        // A locked card stays put, and says so.
        t.run(Cmd::ToggleLock);
        t.drag(m, (m.0 + 200.0, m.1), NO);
        assert_eq!(t.pos("c"), [480.0, 60.0]);
        assert!(t.toast.as_ref().unwrap().text.contains("locked"));
    }

    #[test]
    fn a_box_or_shift_clicks_select_several() {
        let mut t = test();
        t.drag((20.0, 20.0), (1000.0, 200.0), NO);
        assert_eq!(t.picked(), ["a", "c"]);
        let b = t.mid("b");
        t.click(b, SHIFT);
        assert_eq!(t.picked().len(), 3);
        // They move together.
        let m = t.mid("b");
        t.drag(m, (m.0 + 120.0, m.1), NO);
        assert_eq!((t.pos("a")[0], t.pos("c")[0]), (180.0, 600.0));
        // A plain click on one picks just it; on nothing, lets go.
        let m = t.mid("b");
        t.click(m, NO);
        assert_eq!(t.picked(), ["b"]);
        t.click((1150.0, 850.0), NO);
        assert!(t.picked().is_empty());
    }

    #[test]
    fn wires_are_drawn_cut_and_turned_round() {
        let mut t = test();
        let (from, to) = (t.port("a", Side::Right), t.mid("c"));
        // Ports only work on the card in play.
        let m = t.mid("a");
        t.motion(m);
        t.drag(from, to, NO);
        assert_eq!(t.doc.item("c").unwrap().after, ["a"]);
        // Back again would be a loop.
        let (from, to) = (t.port("c", Side::Left), t.mid("a"));
        t.drag(from, to, NO);
        assert!(t.toast.as_ref().unwrap().text.contains("loop"));
        t.select(Sel::Link("a".into(), "c".into()));
        t.run(Cmd::ReverseLink);
        assert_eq!(t.doc.item("a").unwrap().after, ["c"]);
        // The knife, across the wire from a down to b.
        t.run(Cmd::SetTool(Tool::Cut));
        let y = (t.port("a", Side::Bottom).1 + t.port("b", Side::Top).1) / 2.0;
        t.drag((100.0, y), (330.0, y + 3.0), NO);
        assert!(t.doc.item("b").unwrap().after.is_empty());
        t.run(Cmd::Undo);
        assert_eq!(t.doc.item("b").unwrap().after, ["a"]);
    }

    #[test]
    fn letting_a_wire_go_in_space_adds_a_wired_card() {
        let mut t = test();
        let m = t.mid("c");
        t.motion(m);
        let from = t.port("c", Side::Bottom);
        t.drag(from, (650.0, 600.0), NO);
        assert!(t.spot.is_some());
        t.spot_typed("Next");
        t.spot_run(1);
        let new = t.doc.items.last().unwrap();
        assert_eq!(
            (new.title.as_str(), &new.after[..]),
            ("Next", &["c".to_string()][..])
        );
        assert_eq!(new.kind, CardKind::Description);
        // And it's being written in.
        assert_eq!(t.editor.as_ref().unwrap().id, new.id);
        assert!(t.asks.contains(&Ask::FocusBody));
        t.typed(true, "one\rtwo");
        assert_eq!(t.doc.items.last().unwrap().notes, "one\ntwo");
    }

    #[test]
    fn double_clicks_edit_and_add() {
        let mut t = test();
        let m = t.mid("a");
        for _ in 0..2 {
            t.press(m, Button::Left, NO);
            t.release(m);
        }
        assert_eq!(t.editor.as_ref().unwrap().id, "a");
        // Typing is one step of undo.
        t.typed(false, "Pl");
        t.typed(false, "Plan");
        assert_eq!(t.doc.item("a").unwrap().title, "Plan");
        t.run(Cmd::Undo);
        assert!(t.editor.is_none());
        assert_eq!(t.doc.item("a").unwrap().title, "A");
        for _ in 0..2 {
            t.press((900.0, 700.0), Button::Left, NO);
            t.release((900.0, 700.0));
        }
        assert!(t.spot.is_some());
    }

    #[test]
    fn cards_join_and_leave_groups_by_dragging() {
        let mut t = test();
        t.set_picked(vec!["a".into(), "b".into()]);
        t.run(Cmd::Group);
        let Some(Dialog::Name { .. }) = &t.dialog else {
            panic!("asks for a name");
        };
        t.dialog_typed("First steps");
        t.dialog_closed(true);
        let g = t.doc.groups[0].clone();
        assert_eq!(g.name, "First steps");
        assert_eq!(t.doc.members(&g.id).count(), 2);
        // c, dropped between them, joins; dragged far away it leaves.
        let m = t.mid("c");
        t.drag(m, (m.0 - 372.0, m.1 + 156.0), NO);
        assert_eq!(t.doc.item("c").unwrap().group.as_ref(), Some(&g.id));
        let m = t.mid("c");
        t.drag(m, (m.0 + 600.0, m.1 + 400.0), NO);
        assert_eq!(t.doc.item("c").unwrap().group, None);
        // Its name strip moves the group; its menu names what it does.
        let f = t
            .cam
            .screen_rect(&space::group_rect(&t.doc, &g.id).unwrap());
        let strip = (f.x + f.w / 2.0, f.y + 12.0);
        let before = t.pos("a");
        t.drag(strip, (strip.0 + 60.0, strip.1 + 24.0), NO);
        assert_eq!(t.pos("a"), [before[0] + 60.0, before[1] + 24.0]);
        t.press((strip.0 + 60.0, strip.1 + 24.0), Button::Right, NO);
        assert!(
            t.menu
                .contains(&row("Delete group and 2 cards", Cmd::Delete))
        );
        t.release(strip);
        t.run(Cmd::FoldGroup);
        assert!(t.doc.groups[0].folded);
    }

    #[test]
    fn copying_keeps_wires_and_groups() {
        let mut t = test();
        t.set_picked(vec!["a".into(), "b".into()]);
        t.run(Cmd::Group);
        t.dialog_closed(false);
        t.run(Cmd::Copy);
        t.motion((800.0, 500.0));
        t.run(Cmd::Paste);
        assert_eq!((t.doc.items.len(), t.doc.groups.len()), (5, 2));
        let new = t.picked();
        assert_eq!(t.doc.item(&new[1]).unwrap().after, [new[0].clone()]);
        // Plain text becomes a card of its own.
        clip::set_text("Call the venue\r\nAsk about Friday").unwrap();
        t.run(Cmd::Paste);
        let it = t.doc.items.last().unwrap();
        assert_eq!(
            (it.title.as_str(), it.notes.as_str()),
            ("Call the venue", "Ask about Friday")
        );
        t.run(Cmd::CopyText);
        let Clip::Text(s) = clip::get() else { panic!() };
        assert_eq!(s, "Call the venue\nAsk about Friday");
    }

    #[test]
    fn keys_tick_nudge_and_delete() {
        let mut t = test();
        let m = t.mid("a");
        t.click(m, NO);
        assert!(t.key(0x27, NO) && t.key(0x28, SHIFT));
        assert_eq!(t.pos("a"), [72.0, 156.0]);
        t.run(Cmd::ToggleDone);
        assert!(t.doc.item("a").unwrap().is_done());
        assert!(t.key('D' as u32, CTRL));
        assert_eq!(t.doc.items.len(), 4);
        assert!(t.key(0x2E, NO));
        assert_eq!(t.doc.items.len(), 3);
        assert!(t.toast.as_ref().unwrap().undo);
        // Ctrl+Z isn't the canvas's own.
        assert!(!t.key('Z' as u32, CTRL));
    }

    #[test]
    fn the_wheel_zooms_where_it_points() {
        let mut t = test();
        let at = (400.0, 300.0);
        let w = t.cam.world(at.0, at.1);
        t.wheel(120, false, NO, at);
        assert!(t.cam.zoom > 1.1);
        let now = t.cam.world(at.0, at.1);
        assert!((now.0 - w.0).abs() < 1e-6 && (now.1 - w.1).abs() < 1e-6);
        // A touchpad's small steps pan.
        let z = t.cam.zoom;
        t.wheel(-7, false, NO, at);
        assert_eq!(t.cam.zoom, z);
        assert!(t.cam.y > 0.0);
    }

    #[test]
    fn handles_resize_and_double_clicking_them_fits_again() {
        let mut t = test();
        let m = t.mid("a");
        t.click(m, NO);
        let r = space::rect(t.doc.item("a").unwrap()).unwrap();
        // Halfway between the port and the corner, on the right edge.
        let edge = (r.right(), r.y + r.h * 0.27);
        t.drag(edge, (edge.0 + 60.0, edge.1), NO);
        assert_eq!(t.doc.item("a").unwrap().width, Some(space::CARD_W + 60.0));
        for _ in 0..2 {
            t.press((edge.0 + 60.0, edge.1), Button::Left, NO);
            t.release((edge.0 + 60.0, edge.1));
        }
        assert_eq!(t.doc.item("a").unwrap().width, None);
    }

    #[test]
    fn roadmaps_are_saved_switched_and_deleted() {
        let mut t = test();
        t.doc.name = "First".into();
        let first = t.doc.id.clone();
        t.run(Cmd::NewRoadmap);
        t.dialog_typed("Second");
        t.dialog_closed(true);
        let second = t.doc.id.clone();
        assert_ne!(first, second);
        t.open_roadmap(&first);
        assert_eq!((t.doc.name.as_str(), t.doc.items.len()), ("First", 3));
        // Both are on disk, as they were left.
        let again = Store::open_in(t.dir.clone());
        assert_eq!(again.get(&second).unwrap().name, "Second");
        assert_eq!(again.get(&first).unwrap().items, t.doc.items);
        t.run(Cmd::DeleteRoadmap(first.clone()));
        t.dialog_closed(false);
        assert_eq!(t.doc.id, first);
        t.run(Cmd::DeleteRoadmap(first.clone()));
        t.dialog_closed(true);
        assert_eq!(t.doc.id, second);
        assert!(Store::open_in(t.dir.clone()).get(&first).is_none());
    }

    #[test]
    fn changes_while_cards_glide_are_kept() {
        let mut t = test();
        t.set_picked(vec!["a".into(), "c".into()]);
        t.run(Cmd::Align("left"));
        assert!(t.moving());
        // Undo straight away: back to before lining up, in one step.
        t.run(Cmd::Undo);
        assert_eq!(t.pos("c"), [480.0, 60.0]);
        t.set_picked(vec!["a".into(), "c".into()]);
        t.run(Cmd::Align("left"));
        t.run(Cmd::SetColor("red"));
        assert_eq!(t.pos("c"), [60.0, 60.0]);
        assert_eq!(t.doc.item("c").unwrap().color.as_deref(), Some("red"));
    }
}
