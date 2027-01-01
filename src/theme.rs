//! The themes: what the whole app looks like. Each has its own colours, fonts, card shapes,
//! wires, and places for the tools.
//!
//! - Studio dark: near-black, floating rounded panels, a tool rail on the left
//! - Node studio: cards with coloured headers and round ports, tabs above, a bar below
//! - Sketchbook: paper, handwriting, sticky notes and hand-drawn boxes
//! - Bold blocks: thick outlines, hard shadows and loud colours on yellow

use crate::gfx::{Rgb, mix};
use crate::model::{self, CardKind, Item, rgb};
use crate::progress::Progress;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Theme {
    #[default]
    Studio,
    Nodes,
    Sketch,
    Bold,
}

thread_local! {
    /// The theme in use. How tall a card is depends on it (through its fonts), so it's
    /// known everywhere rather than handed along.
    static NOW: Cell<Theme> = const { Cell::new(Theme::Studio) };
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Studio, Theme::Nodes, Theme::Sketch, Theme::Bold];

    pub fn now() -> Theme {
        NOW.get()
    }

    /// Uses this theme from now on.
    pub fn apply(self) {
        NOW.set(self);
    }

    /// What it's called in the settings file, and its fonts' files.
    pub fn id(self) -> &'static str {
        match self {
            Theme::Studio => "studio",
            Theme::Nodes => "nodes",
            Theme::Sketch => "sketch",
            Theme::Bold => "bold",
        }
    }

    /// The theme called `id`; the usual one for a name it doesn't know.
    pub fn of(id: &str) -> Theme {
        Theme::ALL
            .into_iter()
            .find(|t| t.id() == id)
            .unwrap_or_default()
    }

    pub fn name(self) -> &'static str {
        match self {
            Theme::Studio => "Studio dark",
            Theme::Nodes => "Node studio",
            Theme::Sketch => "Sketchbook",
            Theme::Bold => "Bold blocks",
        }
    }

    pub fn font(self) -> &'static str {
        match self {
            Theme::Studio => "Roadmap Studio",
            Theme::Nodes => "Roadmap Nodes",
            Theme::Sketch => "Roadmap Sketch",
            Theme::Bold => "Roadmap Blocks",
        }
    }

    /// Its font files: for plain text, and for titles.
    pub fn font_files(self) -> [&'static [u8]; 2] {
        match self {
            Theme::Studio => [
                include_bytes!("../data/fonts/studio.ttf"),
                include_bytes!("../data/fonts/studio-strong.ttf"),
            ],
            Theme::Nodes => [
                include_bytes!("../data/fonts/nodes.ttf"),
                include_bytes!("../data/fonts/nodes-strong.ttf"),
            ],
            Theme::Sketch => [
                include_bytes!("../data/fonts/sketch.ttf"),
                include_bytes!("../data/fonts/sketch-strong.ttf"),
            ],
            Theme::Bold => [
                include_bytes!("../data/fonts/bold.ttf"),
                include_bytes!("../data/fonts/bold-strong.ttf"),
            ],
        }
    }

    /// How big a heading, a card's title and its text are.
    pub fn sizes(self) -> [f64; 3] {
        match self {
            Theme::Studio => [25.0, 17.0, 14.0],
            Theme::Nodes => [21.0, 15.0, 14.0],
            Theme::Sketch => [38.0, 27.0, 21.0],
            Theme::Bold => [28.0, 19.0, 14.5],
        }
    }

    /// How much bigger small text has to be to read as well as in the other themes.
    pub fn scale(self) -> f64 {
        if self == Theme::Sketch { 1.45 } else { 1.0 }
    }

    /// `size` for text written right to left, which has another font: letters that aren't
    /// small for their size.
    pub fn size_for(self, size: f64, rtl: bool) -> f64 {
        if rtl && self == Theme::Sketch {
            size / 1.3
        } else {
            size
        }
    }

    /// Room the tools take over the canvas: left, top, right and bottom.
    pub fn insets(self) -> [f64; 4] {
        match self {
            Theme::Studio => [80.0, 64.0, 0.0, 0.0],
            Theme::Nodes => [0.0, 0.0, 0.0, 0.0],
            Theme::Sketch => [0.0, 72.0, 0.0, 30.0],
            Theme::Bold => [0.0, 0.0, 0.0, 64.0],
        }
    }

    /// How round a card's corners are, at 100%.
    pub fn card_radius(self) -> f64 {
        match self {
            Theme::Studio => 16.0,
            Theme::Nodes => 10.0,
            Theme::Sketch => 3.0,
            Theme::Bold => 0.0,
        }
    }
}

/// A theme's colours and edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub theme: Theme,
    /// Light text on dark.
    pub dark: bool,
    /// Text and lines, at different strengths.
    pub fg: Rgb,
    /// Text that matters less.
    pub quiet: Rgb,
    pub canvas: Rgb,
    /// The canvas's dots or lines.
    pub grid: Rgb,
    pub card: Rgb,
    pub card_edge: Rgb,
    /// For what's in play: progress, drop targets, the main button of a dialog.
    pub accent: Rgb,
    /// Text on the accent colour.
    pub on_accent: Rgb,
    /// Around what's selected.
    pub select: Rgb,
    /// For what's up next.
    pub next: Rgb,
    pub done: Rgb,
    pub wire: Rgb,
    /// Panels over the canvas, and the bars around it.
    pub panel: Rgb,
    pub panel_edge: Rgb,
    pub edge_w: f64,
    pub radius: f64,
    pub btn_radius: f64,
    /// A button that's on, and what's drawn on it.
    pub on: Rgb,
    pub on_fg: Rgb,
    /// The "Add card" button.
    pub add: Rgb,
    pub on_add: Rgb,
}

impl Palette {
    pub fn of(theme: Theme) -> Palette {
        match theme {
            Theme::Studio => Palette {
                theme,
                dark: true,
                fg: rgb(0xf4f4f6),
                quiet: rgb(0xa3a3ad),
                canvas: rgb(0x111113),
                grid: rgb(0x2a2a2e),
                card: rgb(0x1d1d21),
                card_edge: rgb(0x34343a),
                accent: rgb(0x6ea8ff),
                on_accent: rgb(0x0b1730),
                select: rgb(0x6ea8ff),
                next: rgb(0x6ea8ff),
                done: rgb(0x8fd6a4),
                wire: rgb(0x55555e),
                panel: rgb(0x1c1c20),
                panel_edge: rgb(0x303036),
                edge_w: 1.0,
                radius: 14.0,
                btn_radius: 10.0,
                on: rgb(0x303036),
                on_fg: rgb(0xf4f4f6),
                add: rgb(0xf4f4f6),
                on_add: rgb(0x111114),
            },
            Theme::Nodes => Palette {
                theme,
                dark: true,
                fg: rgb(0xf1f2f5),
                quiet: rgb(0xb4b8c3),
                canvas: rgb(0x24262c),
                grid: rgb(0x2b2d34),
                card: rgb(0x2f3239),
                card_edge: rgb(0x3f434d),
                accent: rgb(0xff8f6b),
                on_accent: rgb(0x17181c),
                select: rgb(0xffffff),
                next: rgb(0xf4c95d),
                done: rgb(0x8ad8a8),
                wire: rgb(0x6fc3f0),
                panel: rgb(0x1d1f24),
                panel_edge: rgb(0x3a3d46),
                edge_w: 1.0,
                radius: 10.0,
                btn_radius: 8.0,
                on: rgb(0x343740),
                on_fg: rgb(0xffffff),
                add: rgb(0xff8f6b),
                on_add: rgb(0x17181c),
            },
            Theme::Sketch => Palette {
                theme,
                dark: false,
                fg: rgb(0x22242b),
                quiet: rgb(0x5f626d),
                canvas: rgb(0xffffff),
                grid: rgb(0xffffff),
                card: rgb(0xffffff),
                card_edge: rgb(0x22242b),
                accent: rgb(0x4a5fd9),
                on_accent: rgb(0xffffff),
                select: rgb(0x4a5fd9),
                next: rgb(0xc22a1f),
                done: rgb(0x1d7a3a),
                wire: rgb(0x22242b),
                panel: rgb(0xffffff),
                panel_edge: rgb(0xd9d9e0),
                edge_w: 1.0,
                radius: 12.0,
                btn_radius: 8.0,
                on: rgb(0xe0e7ff),
                on_fg: rgb(0x22242b),
                add: rgb(0xffe476),
                on_add: rgb(0x22242b),
            },
            Theme::Bold => Palette {
                theme,
                dark: false,
                fg: rgb(0x141414),
                quiet: rgb(0x454545),
                canvas: rgb(0xffd43b),
                grid: rgb(0xffd43b),
                card: rgb(0xffffff),
                card_edge: rgb(0x141414),
                accent: rgb(0xff5b3a),
                on_accent: rgb(0x141414),
                select: rgb(0x2b50ff),
                next: rgb(0xff5b3a),
                done: rgb(0x5fd38d),
                wire: rgb(0x141414),
                panel: rgb(0xffffff),
                panel_edge: rgb(0x141414),
                edge_w: 3.0,
                radius: 0.0,
                btn_radius: 0.0,
                on: rgb(0x141414),
                on_fg: rgb(0xffffff),
                add: rgb(0xff5b3a),
                on_add: rgb(0x141414),
            },
        }
    }

    /// One of the cards' colours, as this theme has it.
    pub fn color(&self, id: &str) -> Rgb {
        // Blue, teal, green, yellow, orange, red, pink, purple, slate.
        const IN: [[u32; 9]; 4] = [
            [
                0x6ea8ff, 0x5ccfd6, 0x8fd6a4, 0xf2cc6b, 0xffa366, 0xff7a85, 0xf59ac3, 0xb99cff,
                0x9fb0c3,
            ],
            [
                0x6fc3f0, 0x6fd6cc, 0x8ad8a8, 0xf4c95d, 0xffb067, 0xff8080, 0xff9ec4, 0xc3a3f5,
                0xa9b4c4,
            ],
            [
                0xd5e6ff, 0xbfeae6, 0xbfe6b4, 0xffe476, 0xffd0a3, 0xffb8b0, 0xffc2d4, 0xdccbff,
                0xdfe3ea,
            ],
            [
                0x8cc7ff, 0x5fd8cc, 0x5fd38d, 0xfff0a8, 0xffa24c, 0xff5b3a, 0xff9ec4, 0xb79bff,
                0xc9d1da,
            ],
        ];
        let n = model::COLORS.iter().position(|c| c.0 == id).unwrap_or(0);
        rgb(IN[self.theme as usize][n])
    }
}

/// What a card is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A panel with round corners.
    Round,
    /// Round corners and a coloured header.
    Node(Rgb),
    /// A sticky note, stuck on a little askew.
    Note,
    /// A box drawn by hand.
    Drawn,
    /// A block with a thick outline and a hard shadow.
    Block,
}

/// How a card looks: what it's filled with, and its text and edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub shape: Shape,
    pub fill: Rgb,
    /// The title's colour, and the text's.
    pub ink: Rgb,
    pub body: Rgb,
    pub edge: Rgb,
}

/// How card `it` looks when it's as far along as `at` says.
pub fn face(p: &Palette, it: &Item, at: &Progress) -> Face {
    let own = it.color.as_deref().map(|c| p.color(c));
    let heading = it.kind == CardKind::Title;
    let dark = rgb(0x17181c);
    match p.theme {
        Theme::Studio => match own {
            // A card with a colour is a deep shade of it.
            Some(c) => Face {
                shape: Shape::Round,
                fill: mix(c, p.card, 0.2),
                ink: p.fg,
                body: mix(p.fg, c, 0.7),
                edge: mix(c, p.card, 0.6),
            },
            None if heading => Face {
                shape: Shape::Round,
                fill: p.fg,
                ink: rgb(0x111114),
                body: rgb(0x111114),
                edge: p.fg,
            },
            None => Face {
                shape: Shape::Round,
                fill: p.card,
                ink: p.fg,
                body: p.quiet,
                edge: p.card_edge,
            },
        },
        Theme::Nodes => {
            let head = own.unwrap_or(match it.kind {
                CardKind::Title => p.accent,
                CardKind::Image => p.color("purple"),
                _ if at.done => p.done,
                _ if at.next => p.next,
                _ => p.color("blue"),
            });
            Face {
                shape: Shape::Node(head),
                fill: p.card,
                ink: if heading { p.fg } else { dark },
                body: rgb(0xc3c7d1),
                edge: p.card_edge,
            }
        }
        Theme::Sketch => {
            // What can be done now is a sticky note; the rest is only sketched in.
            let note = it.kind == CardKind::Description && (own.is_some() || at.next || at.done);
            let fill = own.unwrap_or(match it.kind {
                CardKind::Title | CardKind::Image => p.card,
                _ if at.done => p.color("green"),
                _ if at.next => p.color("yellow"),
                _ => p.color("blue"),
            });
            Face {
                shape: if note { Shape::Note } else { Shape::Drawn },
                fill,
                ink: p.fg,
                body: p.fg,
                edge: p.card_edge,
            }
        }
        Theme::Bold => {
            let black = heading && own.is_none();
            let fill = own.unwrap_or(match it.kind {
                CardKind::Title => p.fg,
                CardKind::Image => p.card,
                _ if at.done => p.done,
                _ if at.next => p.card,
                _ => p.color("blue"),
            });
            let ink = if black { p.card } else { p.fg };
            Face {
                shape: Shape::Block,
                fill,
                ink,
                body: ink,
                edge: p.card_edge,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How well `a` reads on `b` (WCAG's contrast ratio).
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let lum = |c: Rgb| {
            let f = |v: f64| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
        };
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn themes_are_found_by_their_names() {
        for t in Theme::ALL {
            assert_eq!(Theme::of(t.id()), t);
            assert_eq!(Palette::of(t).theme, t);
        }
        assert_eq!(Theme::of("from a newer version"), Theme::Studio);
    }

    #[test]
    fn text_reads_well_on_every_card_of_every_theme() {
        let states = [(false, false), (true, false), (false, true)];
        for t in Theme::ALL {
            let p = Palette::of(t);
            for (a, b, what) in [
                (p.fg, p.canvas, "canvas"),
                (p.fg, p.panel, "panel"),
                (p.quiet, p.panel, "quiet"),
                (p.on_accent, p.accent, "accent"),
                (p.on_add, p.add, "add"),
                (p.on_fg, p.on, "on"),
            ] {
                assert!(contrast(a, b) >= 4.5, "{t:?} {what}: {}", contrast(a, b));
            }
            let colors = model::COLORS.iter().map(|c| Some(c.0.to_string()));
            for color in colors.chain([None]) {
                for kind in [CardKind::Title, CardKind::Description] {
                    for (done, next) in states {
                        let it = Item {
                            kind,
                            color: color.clone(),
                            ..Default::default()
                        };
                        let at = Progress {
                            done,
                            next,
                            step: true,
                            ..Default::default()
                        };
                        let f = face(&p, &it, &at);
                        // In Node studio a step's title is on its header.
                        let under = match f.shape {
                            Shape::Node(head) if kind == CardKind::Description => head,
                            _ => f.fill,
                        };
                        assert!(contrast(f.ink, under) >= 4.5, "{t:?} {color:?} title");
                        assert!(contrast(f.body, f.fill) >= 4.5, "{t:?} {color:?} text");
                    }
                }
            }
        }
    }
}
