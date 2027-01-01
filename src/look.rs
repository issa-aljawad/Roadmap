//! Where things are in the window in each theme, and the words on them: the same on every
//! system.

use crate::app::{App, Cmd, Editor, Panel, Row};
use crate::gfx::{Rect, Rgb};
use crate::model::{CardKind, Roadmap};
use crate::theme::{Face, Palette, Shape, Theme};

pub const SPOT_W: f64 = 400.0;
/// The buttons over the canvas are this big; those of the tools, this.
pub const BTN: f64 = 36.0;
pub const TOOL: f64 = 44.0;
/// The lists that open from the top.
pub const MAPS_W: f64 = 320.0;
pub const TILE_W: f64 = 158.0;
pub const TILE_H: f64 = 126.0;

pub const ADD_W: f64 = 122.0;
pub const ZOOM_W: f64 = 190.0;
/// Sketchbook's tools, and how wide a window has to be to have them at the top.
pub const SKETCH_W: f64 = 8.0 * 40.0 + 7.0 * 2.0 + 10.0;
pub const SKETCH_WIDE: f64 = 900.0;

/// How wide Bold blocks' "Add card" is in a canvas `w` wide.
pub fn bold_add(w: f64) -> f64 {
    if w < 720.0 { 46.0 } else { ADD_W + 20.0 }
}

/// How big Studio's tools are in a canvas `h` high.
pub fn studio_tool(h: f64) -> f64 {
    if h < 540.0 { BTN } else { TOOL }
}

/// Where the tools are over the canvas, in themes that have them there.
pub fn rail_rect(t: Theme, w: f64, h: f64) -> Option<Rect> {
    match t {
        Theme::Studio => {
            let k = studio_tool(h);
            // Seven buttons, a line with room around it, and the spaces between.
            let tall = 7.0 * k + 7.0 + 7.0 * 2.0 + 14.0;
            let top = ((h - tall) / 2.0).max(Theme::Studio.insets()[1] + 2.0);
            Some(Rect::new(16.0, top.round(), k + 14.0, tall))
        }
        Theme::Bold => Some(Rect::new(
            16.0,
            h - 68.0,
            bold_add(w) + 6.0 * 46.0 + 6.0,
            52.0,
        )),
        Theme::Sketch if w < SKETCH_WIDE => Some(Rect::new(16.0, h - 64.0, SKETCH_W, 50.0)),
        _ => None,
    }
}

/// The roadmaps, the open one as it is now.
pub fn maps(a: &App) -> Vec<&Roadmap> {
    let all = a.store.roadmaps.iter();
    all.map(|r| if r.id == a.doc.id { &a.doc } else { r })
        .collect()
}

/// The menu of one of the roadmaps.
pub fn map_menu(id: &str) -> [Row; 4] {
    let id = || id.to_string();
    [
        Row::Do("Rename…".into(), Cmd::RenameRoadmap(id())),
        Row::Do("Duplicate".into(), Cmd::DuplicateRoadmap(id())),
        Row::Line,
        Row::Do("Delete…".into(), Cmd::DeleteRoadmap(id())),
    ]
}

/// The colour under the text being edited.
pub fn editor_fill(f: &Face, e: &Editor) -> Rgb {
    match f.shape {
        Shape::Node(head) if !e.in_body && e.kind == CardKind::Description => head,
        _ => f.fill,
    }
}

/// How tall the strip at the top of the window is.
pub fn bar_h(t: Theme) -> f64 {
    match t {
        Theme::Studio => 64.0,
        Theme::Nodes => 48.0,
        Theme::Sketch => 72.0,
        Theme::Bold => 56.0,
    }
}

/// Small text's size in this theme.
pub fn size(t: Theme, at: f64) -> f64 {
    (at * t.scale()).round()
}

/// What selected text is on. Windows draws the text white, and none of this if it's clear.
pub fn pick(p: &Palette) -> Rgb {
    match p.theme {
        Theme::Studio | Theme::Nodes => (0.18, 0.41, 0.82),
        Theme::Sketch | Theme::Bold => p.select,
    }
}

/// The parts of a 16-pixel picture of a way of lining cards up (left, top, width and
/// height): a guide, and two cards along it.
pub fn align_bars(how: &str) -> [(f64, f64, f64, f64); 3] {
    match how {
        "left" => [
            (1.0, 0.0, 1.0, 16.0),
            (4.0, 3.0, 11.0, 4.0),
            (4.0, 9.0, 7.0, 4.0),
        ],
        "hcenter" => [
            (7.5, 0.0, 1.0, 16.0),
            (2.0, 3.0, 12.0, 4.0),
            (4.0, 9.0, 8.0, 4.0),
        ],
        "right" => [
            (14.0, 0.0, 1.0, 16.0),
            (1.0, 3.0, 11.0, 4.0),
            (5.0, 9.0, 7.0, 4.0),
        ],
        "top" => [
            (0.0, 1.0, 16.0, 1.0),
            (3.0, 4.0, 4.0, 11.0),
            (9.0, 4.0, 4.0, 7.0),
        ],
        "vcenter" => [
            (0.0, 7.5, 16.0, 1.0),
            (3.0, 2.0, 4.0, 12.0),
            (9.0, 4.0, 4.0, 8.0),
        ],
        "bottom" => [
            (0.0, 14.0, 16.0, 1.0),
            (3.0, 1.0, 4.0, 11.0),
            (9.0, 5.0, 4.0, 7.0),
        ],
        "hspread" => [
            (0.0, 2.0, 3.0, 12.0),
            (6.5, 2.0, 3.0, 12.0),
            (13.0, 2.0, 3.0, 12.0),
        ],
        _ => [
            (2.0, 0.0, 12.0, 3.0),
            (2.0, 6.5, 12.0, 3.0),
            (2.0, 13.0, 12.0, 3.0),
        ],
    }
}

/// The app-wide shortcut for `key` (Windows' code for it), if it is one. While typing, the
/// text box keeps the ones it has itself.
pub fn shortcut(key: u32, ctrl: bool, shift: bool, alt: bool, typing: bool) -> Option<Cmd> {
    if key == 0x78 {
        return Some(Cmd::Show(Panel::Maps));
    }
    if !ctrl || alt {
        return None;
    }
    let letter = char::from_u32(key).filter(char::is_ascii_alphanumeric);
    Some(match (letter, shift) {
        (Some('Z'), false) if !typing => Cmd::Undo,
        (Some('Z'), true) | (Some('Y'), _) if !typing => Cmd::Redo,
        (Some('N'), false) => Cmd::AddCard,
        (Some('N'), true) => Cmd::NewRoadmap,
        (Some('M'), true) => Cmd::AddTitle,
        (Some('T'), true) => Cmd::Tidy,
        (Some('K'), true) => Cmd::Show(Panel::Themes),
        (Some('G'), false) => Cmd::Group,
        (Some('G'), true) => Cmd::Ungroup,
        (Some('E'), false) => Cmd::ExportMarkdown,
        (Some('E'), true) => Cmd::ExportPicture,
        (Some('0'), _) => Cmd::ZoomFit,
        (Some('1'), _) => Cmd::ZoomReset,
        _ => match key {
            0xBB | 0x6B => Cmd::ZoomIn,
            0xBD | 0x6D => Cmd::ZoomOut,
            0xBF => Cmd::Shortcuts,
            _ => return None,
        },
    })
}

/// The keys, for the list of them: what each does, by section.
pub const SHORTCUTS: [(&str, &[(&str, &str)]); 3] = [
    (
        "Cards",
        &[
            ("Add a card", "Space"),
            ("Add a connected card", "Shift+N"),
            ("Edit the selected card", "Enter"),
            ("Finish editing", "Esc"),
            ("Rename", "F2"),
            ("Move the selected cards", "Arrow keys"),
            ("Copy, cut, paste", "Ctrl+C, X, V"),
            ("Duplicate", "Ctrl+D"),
            ("Lock in place", "Ctrl+L"),
            ("Group, ungroup", "Ctrl+G, Ctrl+Shift+G"),
            ("Select all", "Ctrl+A"),
            ("Delete", "Del"),
            ("Tidy up", "Ctrl+Shift+T"),
        ],
    ),
    (
        "View",
        &[
            ("Select, look around, cut", "V, H, C"),
            ("Zoom in, zoom out", "Ctrl++, Ctrl+-"),
            ("Zoom to fit, to 100%", "Ctrl+0, Ctrl+1"),
            ("Zoom to the selection", "F"),
            ("Show the roadmaps", "F9"),
            ("Change the theme", "Ctrl+Shift+K"),
        ],
    ),
    (
        "Roadmap",
        &[
            ("New roadmap", "Ctrl+Shift+N"),
            ("Undo, redo", "Ctrl+Z, Ctrl+Y"),
            ("Export as Markdown", "Ctrl+E"),
            ("Export as picture", "Ctrl+Shift+E"),
        ],
    ),
];
