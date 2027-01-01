//! The window: the canvas, what floats over it, and the bars around it, laid out the way
//! the theme in use has them. It's made of WinUI 3's controls, styled by `skin`. What it
//! all does is in `app`.

use crate::app::{
    ALIGNS, App, Ask, Bar, BarMore, Button as Press, Cmd, Cursor, Dialog, Editor, Export, Mods,
    Panel, Row, Spot, Toast, Tool, shown_name,
};
use crate::gfx::{Gfx, Pictures, Pt, Rect, Rgb, mix};
use crate::model::{COLORS, CardKind, Item, Roadmap};
use crate::skin::{self, bar_h};
use crate::space::{self, Handle};
use crate::store::Store;
use crate::text::{Style, label};
use crate::theme::{Face, Palette, Shape, Theme, face};
use crate::{images, progress, wheel, win};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use windows_canvas as wc;
use windows_reactor::*;

/// What the text boxes are called, for screen readers and for finding them.
const TITLE: &str = "Card title";
const BODY: &str = "Card text";
const NAME: &str = "Name";
const SPOT_W: f64 = 400.0;
/// The buttons over the canvas are this big; those of the tools, this.
const BTN: f64 = 36.0;
const TOOL: f64 = 44.0;
/// The lists that open from the top.
const MAPS_W: f64 = 320.0;
const TILE_W: f64 = 158.0;
const TILE_H: f64 = 126.0;
/// Room Windows' own buttons take at the top right.
const CAPTION_W: f64 = 146.0;

#[derive(Clone, Debug)]
pub enum Msg {
    /// Something changed: show it, and do what the app asks for.
    Refresh,
    Window(isize),
    Save,
    ToastOver(u32),
    ShowTip(String),
    Images(Vec<PathBuf>, Pt, Option<String>),
    Replace(String, PathBuf),
    Export(Export, PathBuf),
    Nothing,
    /// A step of `ROADMAP_SCRIPT`.
    Script(usize),
}

/// What every button and box holds on to, to act on the app.
#[derive(Clone)]
struct Link {
    app: Rc<RefCell<App>>,
    canvas: wc::Invalidator,
    send: LocalSender<Msg>,
    /// Where the canvas starts in the window.
    origin: Rc<Cell<Pt>>,
}

impl Link {
    /// Does something to the app, and shows what came of it.
    fn act<R>(&self, f: impl FnOnce(&mut App) -> R) -> R {
        let (r, redraw, refresh) = {
            let mut a = self.app.borrow_mut();
            let r = f(&mut a);
            let refresh = a.refresh || a.save_due || !a.asks.is_empty();
            (r, std::mem::take(&mut a.redraw), refresh)
        };
        if redraw {
            self.canvas.invalidate();
        }
        if refresh {
            let _ = self.send.send(Msg::Refresh);
        }
        r
    }

    fn run(&self, c: Cmd) -> impl Fn() + 'static + use<> {
        let l = self.clone();
        move || l.act(|a| a.run(c.clone()))
    }

    fn on<F: Fn(&mut App) + 'static>(&self, f: F) -> impl Fn() + 'static + use<F> {
        let l = self.clone();
        move || {
            l.act(|a| {
                a.refresh = true;
                f(a)
            })
        }
    }

    /// A menu of `rows`.
    fn menu(&self, rows: &[Row]) -> Menu {
        fn items(rows: &[Row], cmds: &mut Vec<Cmd>, lines: &mut usize) -> Vec<MenuItem> {
            rows.iter()
                .map(|r| match r {
                    Row::Do(label, c) => {
                        cmds.push(c.clone());
                        MenuItem::item(format!("{}", cmds.len() - 1), label.as_str())
                    }
                    Row::Sub(label, rows) => {
                        *lines += 1;
                        let key = format!("sub{lines}");
                        MenuItem::submenu(key, label.as_str(), items(rows, cmds, lines))
                    }
                    Row::Line => {
                        *lines += 1;
                        MenuItem::separator(format!("line{lines}"))
                    }
                })
                .collect()
        }
        let (mut cmds, mut lines) = (vec![], 0);
        let items = items(rows, &mut cmds, &mut lines);
        let l = self.clone();
        Menu::new(items, move |k: Key| {
            let hit = (0..cmds.len()).find(|n| k == Key::from(format!("{n}")));
            if let Some(n) = hit {
                l.act(|a| a.run(cmds[n].clone()));
            }
        })
    }
}

/// What gets the keyboard next, and where its caret goes.
#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Canvas,
    Title { all: bool },
    Body,
    Spot,
}

pub struct Ui {
    l: Link,
    canvas: View,
    surface: ElementRef<Border>,
    title: ElementRef<TextBox>,
    body: ElementRef<TextBox>,
    spot: ElementRef<TextBox>,
    focus: (u32, Focus),
    hwnd: isize,
    placement: Rc<Cell<Option<WindowPlacement>>>,
    save: Option<ComponentTimer>,
    toast: Option<(u32, ComponentTimer)>,
    /// What's being pointed at, and whether its tip shows yet.
    tip: Option<(String, Option<Pt>, ComponentTimer)>,
    tasks: Vec<ComponentTask>,
    script: Vec<String>,
    script_timer: Option<ComponentTimer>,
}

impl Component for Ui {
    type Input = ();
    type Message = Msg;

    fn create(_: &(), c: &ComponentContext<Self>) -> Self {
        let l = Link {
            app: Rc::new(RefCell::new(App::open(Store::open()))),
            canvas: wc::Invalidator::new(),
            send: c.sender(),
            origin: Rc::default(),
        };
        let _ = c.run_window(|h| Msg::Window(h.as_raw() as isize));
        let script = std::env::var("ROADMAP_SCRIPT").unwrap_or_default();
        Ui {
            canvas: canvas(&l),
            l,
            surface: ElementRef::new(),
            title: ElementRef::new(),
            body: ElementRef::new(),
            spot: ElementRef::new(),
            focus: (0, Focus::Canvas),
            hwnd: 0,
            placement: Rc::default(),
            save: None,
            toast: None,
            tip: None,
            tasks: vec![],
            script: script
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            script_timer: None,
        }
    }

    fn update(&mut self, m: Msg, c: &ComponentContext<Self>) {
        let l = self.l.clone();
        match m {
            Msg::Refresh | Msg::Nothing => {}
            Msg::Window(h) => {
                self.hwnd = h;
                win::set_icon(h);
                let l2 = l.clone();
                win::before_close(h, move || {
                    l2.act(|a| {
                        let open = a.dialog.is_some();
                        if open {
                            a.dialog_closed(false);
                        }
                        open
                    })
                });
                let l2 = l.clone();
                wheel::listen(move |t| {
                    let (x, y) = l2.origin.get();
                    let at = (t.at.0 - x, t.at.1 - y);
                    l2.act(|a| {
                        let (w, h) = a.view_size();
                        let over = a.floats.iter().any(|f| f.contains(at.0, at.1));
                        let inside = at.0 >= 0.0 && at.1 >= 0.0 && at.0 < w && at.1 < h;
                        if inside && !over && a.dialog.is_none() {
                            let m = Mods {
                                ctrl: t.ctrl,
                                shift: t.shift,
                            };
                            a.wheel(t.delta, t.sideways, m, at);
                        }
                    });
                });
                l.act(|a| a.asks.push(Ask::FocusCanvas));
                if !self.script.is_empty() {
                    let t = c.set_timeout(Duration::from_millis(1200), Msg::Script(0));
                    self.script_timer = Some(t);
                }
            }
            Msg::Save => {
                self.save = None;
                l.act(App::save_now);
            }
            Msg::ToastOver(n) => l.act(|a| {
                if a.toast.as_ref().is_some_and(|t| t.n == n) {
                    a.toast = None;
                }
            }),
            Msg::ShowTip(text) => {
                let at = l.app.borrow().pointer;
                if let Some(t) = self.tip.as_mut().filter(|t| t.0 == text) {
                    t.1 = Some(at);
                }
            }
            Msg::Images(files, at, link) => l.act(|a| a.add_images(&files, at, link)),
            Msg::Replace(id, file) => l.act(|a| a.replace_image(&id, &file)),
            Msg::Export(what, path) => l.act(|a| a.export(what, &path)),
            Msg::Script(n) => self.script_step(n, c),
        }
        self.settle(c);
    }

    fn view(&self, _: &(), c: &mut ViewContext<Self>) -> View {
        let l = &self.l;
        let mut a = l.app.borrow_mut();
        a.refresh = false;
        let a = &mut *a;
        self.window(a, c);

        let ((n, focus), hwnd) = (self.focus, self.hwnd);
        let (surface, title, body, spot) = (
            self.surface.clone(),
            self.title.clone(),
            self.body.clone(),
            self.spot.clone(),
        );
        c.use_effect("focus", n, move || {
            match focus {
                Focus::Canvas => {
                    let _ = surface.request_focus();
                }
                Focus::Title { all } => {
                    if title.request_focus() {
                        win::caret(hwnd, TITLE, all);
                    }
                }
                Focus::Body => {
                    if body.request_focus() {
                        win::caret(hwnd, BODY, false);
                    }
                }
                Focus::Spot => {
                    let _ = spot.request_focus();
                }
            }
            None
        });

        let naming = match &a.dialog {
            Some(Dialog::Name { what, .. }) => Some(what.clone()),
            _ => None,
        };
        c.use_effect("naming", naming.clone(), move || {
            if naming.is_some() {
                win::caret(hwnd, NAME, true);
            }
            None
        });

        // Text boxes look like what they're for.
        let boxes = match (&a.editor, a.editor_face()) {
            (Some(e), Some(f)) => skin::Box::Card {
                ink: if e.in_body { f.body } else { f.ink },
                on: editor_fill(&f, e),
                strong: !e.in_body,
            },
            _ => skin::Box::Field,
        };
        skin::set(&a.pal, boxes);

        let theme = a.pal.theme;
        // Everything but the canvas is made again for another theme.
        let part = |name: &str, v: View| keyed(format!("{name} {}", theme.id()), v);
        // Some themes have a bar above the canvas; in others it goes up to the window's top.
        let under = docked(theme);
        l.origin.set((0.0, if under { bar_h(theme) } else { 0.0 }));
        let mut over = vec![keyed("surface", self.surface(a))];
        let overlay = self.overlay(a).into();
        if let Some(v) = self.rail(a) {
            over.push(part("rail", v));
        }
        if theme != Theme::Nodes {
            over.push(part("view", self.view_controls(a)));
        }
        over.push(part("overlay", overlay));
        if let Some(t) = &a.toast {
            over.push(part("toast", self.toast_view(a, t)));
        }
        let space = Grid::new()
            .grid_row(under as i32)
            .grid_row_span(2 - under as i32)
            .keyed_children(over);
        let keys = {
            let l = l.clone();
            let send = c.sender();
            RoutedCallback::new(move |k: KeyEventInfo| {
                let typing = {
                    let Ok(a) = l.app.try_borrow() else {
                        return false;
                    };
                    a.editor.is_some() || a.spot.is_some()
                };
                match shortcut(&k, typing) {
                    Some(cmd) => {
                        l.act(|a| a.run(cmd));
                        let _ = send.send(Msg::Refresh);
                        true
                    }
                    None => false,
                }
            })
        };
        let mut parts: Vec<KeyedView> =
            vec![keyed("space", space), part("title", self.title_bar(a))];
        if theme == Theme::Nodes {
            parts.push(part("bottom", self.bottom_bar(a)));
        }
        Border::new()
            .background(color(a.pal.canvas, 1.0))
            .on_preview_key_down(keys)
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                    .keyed_children(parts),
            )
            .content_dialog(self.dialog(a))
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        let mut a = self.l.app.borrow_mut();
        a.save_now();
        if let Some(p) = self.placement.get() {
            let s = &mut a.store.settings;
            s.maximized = p.maximized;
            s.placement = Some([p.x, p.y, p.width, p.height]);
        }
        a.store.save_settings();
    }
}

/// The app-wide shortcuts. While typing, the text box keeps the ones it has itself.
fn shortcut(k: &KeyEventInfo, typing: bool) -> Option<Cmd> {
    let m = k.modifiers;
    let (ctrl, shift) = (
        m.contains(InputModifiers::CONTROL),
        m.contains(InputModifiers::SHIFT),
    );
    if k.key.0 == 0x78 {
        return Some(Cmd::Show(Panel::Maps));
    }
    if !ctrl || m.contains(InputModifiers::ALT) {
        return None;
    }
    let letter = char::from_u32(k.key.0).filter(char::is_ascii_alphanumeric);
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
        _ => match k.key.0 {
            0xBB | 0x6B => Cmd::ZoomIn,
            0xBD | 0x6D => Cmd::ZoomOut,
            0xBF => Cmd::Shortcuts,
            _ => return None,
        },
    })
}

/// The canvas itself. It's made once: it draws whatever the app says now.
fn canvas(l: &Link) -> View {
    let (l, again) = (l.clone(), l.clone());
    let pictures = Pictures::default();
    let inv = l.canvas.clone();
    wc::Canvas::invalidated(&inv, move |x| {
        let mut a = l.app.borrow_mut();
        if x.device_changed() {
            pictures.clear();
        }
        a.resized(x.width as f64, x.height as f64);
        a.tick();
        a.redraw = false;
        a.paint(&Gfx::new(x, x.device(), &pictures)?);
        if a.refresh || a.save_due {
            let _ = l.send.send(Msg::Refresh);
        }
        Ok(())
    })
    .on_submitted(move || {
        if again.app.borrow().moving() {
            again.canvas.invalidate();
        }
    })
    .into()
}

fn color((r, g, b): Rgb, a: f64) -> Color {
    let byte = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::argb(byte(a), byte(r), byte(g), byte(b))
}

/// Does this theme have a bar above the canvas (rather than panels over it)?
fn docked(t: Theme) -> bool {
    matches!(t, Theme::Nodes | Theme::Bold)
}

/// Text in the theme's font.
fn txt(p: &Palette, s: impl AsRef<str>, size: f64) -> TextBlock {
    let size = skin::size(p.theme, size);
    TextBlock::new()
        .text(s.as_ref())
        .font_family(skin::font(p.theme, false))
        .font_size(p.theme.size_for(size, crate::text::rtl(s.as_ref())))
        .foreground(color(p.fg, 1.0))
}

/// Text that matters less.
fn quiet(p: &Palette, s: impl AsRef<str>, size: f64) -> TextBlock {
    txt(p, s, size).foreground(color(p.quiet, 1.0))
}

fn strong(p: &Palette, s: impl AsRef<str>, size: f64) -> TextBlock {
    txt(p, s, size).font_family(skin::font(p.theme, true))
}

fn icon(glyph: &str, size: f64) -> FontIcon {
    FontIcon::new().glyph(glyph).font_size(size)
}

/// A panel floating over the canvas.
fn panel(p: &Palette) -> Border {
    Border::new()
        .corner_radius(p.radius)
        .background(color(p.panel, 1.0))
        .border_brush(color(p.panel_edge, 1.0))
        .border_thickness(p.edge_w)
}

/// Puts something over the canvas with its top left corner at `x`, `y`.
fn put(b: Border, x: f64, y: f64) -> Border {
    b.margin(Thickness::new(x, y, 0.0, 0.0))
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Top)
}

fn row_of(buttons: Vec<View>) -> StackPanel {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(2.0)
        .children(buttons)
}

/// A thin line between buttons.
fn divider(p: &Palette) -> View {
    Border::new()
        .width(1.0)
        .height(20.0)
        .margin(Thickness::xy(3.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .background(color(p.panel_edge, 1.0))
        .into()
}

/// A flat square button showing `content`; `on` when what it does is in effect.
fn tool(p: &Palette, content: impl Into<View>, on: bool) -> Button {
    let b = Button::new()
        .style(ButtonStyle::Subtle)
        .width(BTN)
        .height(BTN)
        .padding(0.0)
        .content(content);
    if on {
        b.background(color(p.on, 1.0))
    } else {
        b
    }
}

/// The same, showing one of Windows' icons.
fn glyph(p: &Palette, g: &str, size: f64, on: bool) -> Button {
    let i = icon(g, size);
    tool(
        p,
        if on {
            i.foreground(color(p.on_fg, 1.0))
        } else {
            i
        },
        on,
    )
}

/// A 16-pixel picture of a way of lining cards up: a guide, and two cards along it.
fn align_icon(p: &Palette, how: &str) -> Canvas {
    let c = color(p.fg, 0.9);
    let bars: [(f64, f64, f64, f64); 3] = match how {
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
    };
    Canvas::new()
        .width(16.0)
        .height(16.0)
        .children(bars.map(|(x, y, w, h)| {
            let r = Rectangle::new().fill(c).width(w).height(h);
            View::from(r.radius_x(0.5).radius_y(0.5).canvas_left(x).canvas_top(y))
        }))
}

impl Ui {
    /// Does what the app asked for, and starts the clocks it needs.
    fn settle(&mut self, c: &ComponentContext<Self>) {
        let l = self.l.clone();
        let (asks, save_due, toast, tip, dialog) = {
            let mut a = l.app.borrow_mut();
            let asks = std::mem::take(&mut a.asks);
            let toast = a.toast.as_ref().map(|t| (t.n, t.undo));
            (asks, a.save_due, toast, a.tip(), a.dialog.is_some())
        };
        for ask in asks {
            let f = match ask {
                Ask::FocusCanvas => Focus::Canvas,
                Ask::FocusTitle { all } => Focus::Title { all },
                Ask::FocusBody => Focus::Body,
                Ask::FocusSpot => Focus::Spot,
                Ask::Open(p) => {
                    win::open(&p);
                    continue;
                }
                other => {
                    self.ask_files(other, c);
                    continue;
                }
            };
            // Only what's being typed has a box: the rest of the card is drawn.
            if let Focus::Title { .. } | Focus::Body = f {
                l.act(|a| {
                    if let Some(e) = &mut a.editor {
                        e.in_body = f == Focus::Body;
                        a.redraw = true;
                    }
                });
            }
            // A dialog has the keyboard to itself.
            if !dialog {
                self.focus = (self.focus.0 + 1, f);
            }
        }
        if save_due && self.save.is_none() {
            self.save = Some(c.set_timeout(Duration::from_millis(500), Msg::Save));
        }
        match toast {
            Some((n, _)) if self.toast.as_ref().is_some_and(|t| t.0 == n) => {}
            Some((n, undo)) => {
                let wait = Duration::from_secs(if undo { 6 } else { 4 });
                self.toast = Some((n, c.set_timeout(wait, Msg::ToastOver(n))));
            }
            None => self.toast = None,
        }
        match tip {
            Some(t) if self.tip.as_ref().is_some_and(|x| x.0 == t) => {}
            Some(t) => {
                let timer = c.set_timeout(Duration::from_millis(700), Msg::ShowTip(t.clone()));
                self.tip = Some((t, None, timer));
            }
            None => self.tip = None,
        }
    }

    /// Asks for files. Windows' dialogs run on a thread of their own, so the window
    /// stays alive behind them.
    fn ask_files(&mut self, ask: Ask, c: &ComponentContext<Self>) {
        let hwnd = self.hwnd;
        let dialog = move || rfd::FileDialog::new().set_parent(&win::Parent(hwnd));
        let pictures = move |title: &str| {
            dialog()
                .set_title(title)
                .add_filter("Pictures", &images::KINDS)
        };
        let task = c.spawn_background(move |_| {
            let done = match ask {
                Ask::PickImages { at, link } => pictures("Add Pictures")
                    .pick_files()
                    .map(|f| Msg::Images(f, at, link)),
                Ask::ReplaceImage(id) => pictures("Replace Picture")
                    .pick_file()
                    .map(|f| Msg::Replace(id, f)),
                Ask::Save { what, name } => {
                    let (title, kind, ext) = match what {
                        Export::Canvas => (
                            "Export to Obsidian Canvas (choose a folder in your vault)",
                            "Obsidian canvas",
                            "canvas",
                        ),
                        Export::Markdown => ("Export as Markdown", "Markdown", "md"),
                        Export::Picture => ("Export as Picture", "PNG picture", "png"),
                    };
                    dialog()
                        .set_title(title)
                        .set_file_name(name)
                        .add_filter(kind, &[ext])
                        .save_file()
                        .map(|f| Msg::Export(what, f))
                }
                _ => None,
            };
            done.unwrap_or(Msg::Nothing)
        });
        self.tasks.push(task);
    }

    // ---------- The window ----------

    fn window(&self, a: &App, c: &mut ViewContext<Self>) {
        let s = &a.store.settings;
        let mut v = WindowVisuals::new()
            .client_size(s.width.max(640) as f64, s.height.max(480) as f64)
            .theme(if a.pal.dark {
                WindowTheme::Dark
            } else {
                WindowTheme::Light
            });
        if let Some([x, y, width, height]) = s.placement.filter(|p| p[2] > 200 && p[3] > 200)
            && win::on_screen([x, y, width, height])
        {
            v = v.initial_placement(WindowPlacement {
                x,
                y,
                width,
                height,
                maximized: s.maximized,
            });
        }
        c.window_visuals(v);
        c.window_title(format!("{} – Roadmap", shown_name(&a.doc.name)));
        let p = self.placement.clone();
        c.on_window_placement(move |w: WindowPlacement| p.set(Some(w)));
    }

    /// The strip at the top, which also moves the window.
    fn title_bar(&self, a: &App) -> View {
        let (l, p) = (&self.l, &a.pal);
        let t = p.theme;
        let wide = a.view_size().0;
        let plan = progress::plan(&a.doc);
        let b = |g: &str, tip: &str, c: Cmd, on: bool| -> View {
            glyph(p, g, 16.0, on)
                .automation_name(tip)
                .on_click(l.run(c))
                .tooltip_with(Tooltip::text(tip).placement(TooltipPlacement::Bottom))
        };
        let themes = b(
            "\u{E790}",
            "Theme (Ctrl+Shift+K)",
            Cmd::Show(Panel::Themes),
            a.panel == Some(Panel::Themes),
        );
        let more = glyph(p, "\u{E712}", 16.0, false)
            .automation_name("More")
            .menu(l.menu(&a.main_menu()));
        let summary = || {
            quiet(p, plan.summary(), 13.0)
                .vertical_alignment(VerticalAlignment::Center)
                .margin(Thickness::xy(6.0, 0.0))
        };
        // The roadmap's name: it opens the list of them.
        let name = |size: f64, max: f64| {
            let c = Cmd::Show(Panel::Maps);
            Button::new()
                .style(ButtonStyle::Subtle)
                .height(BTN)
                .padding(Thickness::xy(10.0, 0.0))
                .automation_name("Roadmaps")
                .on_click(l.run(c))
                .content(
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(9.0)
                        .children((
                            strong(p, shown_name(&a.doc.name), size)
                                .max_width(max)
                                .text_trimming(TextTrimming::CharacterEllipsis)
                                .vertical_alignment(VerticalAlignment::Center),
                            icon("\u{E70D}", 10.0).foreground(color(p.quiet, 1.0)),
                        )),
                )
                .tooltip_with(Tooltip::text("Roadmaps (F9)").placement(TooltipPlacement::Bottom))
        };
        let center = VerticalAlignment::Center;
        let bar = TitleBar::new();
        let bar = match t {
            Theme::Studio => {
                let mut right = vec![];
                if wide > 760.0 {
                    right.extend([progress_bar(p, plan.fraction(), 8.0), summary().into()]);
                }
                right.extend([themes, more]);
                let pill = |v: View| {
                    panel(p)
                        .height(46.0)
                        .padding(Thickness::xy(4.0, 4.0))
                        .vertical_alignment(center)
                        .content(v)
                };
                bar.left_header(pill(name(14.0, 320.0)).margin(Thickness::new(16.0, 0.0, 0.0, 0.0)))
                    .right_header(
                        pill(row_of(right).into()).margin(Thickness::new(0.0, 0.0, 12.0, 0.0)),
                    )
            }
            Theme::Sketch => {
                let bar = bar
                    .left_header(
                        Border::new()
                            .margin(Thickness::new(14.0, 0.0, 0.0, 0.0))
                            .vertical_alignment(center)
                            .content(name(18.0, 190.0)),
                    )
                    .right_header(
                        Border::new()
                            .margin(Thickness::new(0.0, 0.0, 8.0, 0.0))
                            .vertical_alignment(center)
                            .content(row_of(vec![themes, more])),
                    );
                if wide >= SKETCH_WIDE {
                    bar.content(
                        self.sketch_tools(a)
                            .horizontal_alignment(HorizontalAlignment::Center),
                    )
                } else {
                    bar
                }
            }
            _ => {
                let brand = strong(p, "Roadmap", if t == Theme::Bold { 18.0 } else { 14.0 })
                    .vertical_alignment(center)
                    .margin(Thickness::new(14.0, 0.0, 12.0, 0.0));
                let mut left: Vec<View> = vec![];
                // What's left for the tabs, beside everything else.
                let mut room = wide - CAPTION_W - 4.0 * BTN - 30.0;
                if wide > 760.0 {
                    left.push(brand.into());
                    room -= if t == Theme::Bold { 120.0 } else { 90.0 };
                }
                let mut right = vec![];
                if wide > 900.0 {
                    right.push(summary().into());
                    room -= label(&plan.summary(), 13.0, false, None).w + 16.0;
                }
                right.extend([themes, more]);
                left.extend(self.tabs(a, room));
                left.push(b(
                    "\u{E710}",
                    "New roadmap (Ctrl+Shift+N)",
                    Cmd::NewRoadmap,
                    false,
                ));
                left.push(b(
                    "\u{E70D}",
                    "All roadmaps (F9)",
                    Cmd::Show(Panel::Maps),
                    a.panel == Some(Panel::Maps),
                ));
                let right = row_of(right).vertical_alignment(center);
                bar.left_header(row_of(left).height(bar_h(t)))
                    .right_header(right.margin(Thickness::new(0.0, 0.0, 8.0, 0.0)))
            }
        };
        let back = Border::new().height(bar_h(t));
        let back = match t {
            Theme::Nodes => back.background(color(p.panel, 1.0)),
            Theme::Bold => back
                .background(color(p.panel, 1.0))
                .border_brush(color(p.fg, 1.0))
                .border_thickness(Thickness::new(0.0, 0.0, 0.0, 3.0)),
            _ => back,
        };
        back.content(bar.height(bar_h(t))).into()
    }

    /// A tab for each roadmap, as many as there's room for; the open one always.
    fn tabs(&self, a: &App, room: f64) -> Vec<View> {
        let (l, p) = (&self.l, &a.pal);
        let bold = p.theme == Theme::Bold;
        let maps = maps(a);
        let width = |r: &Roadmap| label(shown_name(&r.name), 14.0, true, Some(170.0)).w + 36.0;
        let open = maps.iter().position(|r| r.id == a.doc.id).unwrap_or(0);
        let mut left = room - width(maps[open]);
        let mut shown = vec![open];
        for (n, r) in maps.iter().enumerate().filter(|(n, _)| *n != open) {
            left -= width(r) + 4.0;
            if left < 0.0 {
                break;
            }
            shown.push(n);
        }
        shown.sort_unstable();
        shown
            .into_iter()
            .map(|n| {
                let (r, on) = (maps[n], n == open);
                let words = if on || bold { strong } else { quiet };
                let name = words(p, shown_name(&r.name), 14.0)
                    .max_width(170.0)
                    .text_trimming(TextTrimming::CharacterEllipsis);
                let id = r.id.clone();
                let b = Button::new()
                    .style(ButtonStyle::Subtle)
                    .automation_name(shown_name(&r.name))
                    .padding(Thickness::xy(16.0, 0.0))
                    .on_click({
                        let l = l.clone();
                        move || l.act(|a| a.open_roadmap(&id))
                    })
                    .content(name)
                    .menu(l.menu(&map_menu(&r.id)));
                match (bold, on) {
                    (true, _) => {
                        let edge = if on { p.fg } else { p.panel };
                        Border::new()
                            .height(38.0)
                            .vertical_alignment(VerticalAlignment::Center)
                            .background(color(if on { p.canvas } else { p.panel }, 1.0))
                            .border_brush(color(edge, 1.0))
                            .border_thickness(3.0)
                            .content(b)
                            .into()
                    }
                    (false, true) => Border::new()
                        .background(color(p.canvas, 1.0))
                        .border_brush(color(p.accent, 1.0))
                        .border_thickness(Thickness::new(0.0, 2.0, 0.0, 0.0))
                        .content(b)
                        .into(),
                    _ => Border::new().content(b).into(),
                }
            })
            .collect()
    }

    // ---------- What opens from the top ----------

    /// The list of roadmaps, and where it is on the canvas.
    fn maps_view(&self, a: &App) -> (Border, Rect) {
        let (l, p) = (&self.l, &a.pal);
        let row_h = if p.theme == Theme::Sketch { 66.0 } else { 58.0 };
        let maps = maps(a);
        let rows = maps.iter().map(|r| {
            let plan = progress::plan(r);
            let on = r.id == a.doc.id;
            let id = r.id.clone();
            let open = Button::new()
                .style(ButtonStyle::Subtle)
                .height(row_h - 4.0)
                .padding(Thickness::xy(12.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .vertical_content_alignment(VerticalAlignment::Center)
                .automation_name(format!("Open {}", shown_name(&r.name)))
                .on_click({
                    let l = l.clone();
                    move || {
                        l.act(|a| {
                            a.open_roadmap(&id);
                            a.panel = None;
                            a.refresh = true;
                        })
                    }
                })
                .content(
                    StackPanel::new().spacing(3.0).children((
                        strong(p, shown_name(&r.name), 14.0)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                        StackPanel::new()
                            .orientation(Orientation::Horizontal)
                            .spacing(4.0)
                            .children(if plan.steps > 0 {
                                vec![
                                    progress_bar(p, plan.fraction(), 0.0),
                                    quiet(p, plan.summary(), 12.0).into(),
                                ]
                            } else {
                                vec![quiet(p, plan.summary(), 12.0).into()]
                            }),
                    )),
                );
            let more = glyph(p, "\u{E712}", 14.0, false)
                .automation_name(format!("More for {}", shown_name(&r.name)))
                .menu(l.menu(&map_menu(&r.id)));
            let fill = if on {
                mix(p.fg, p.panel, 0.09)
            } else {
                p.panel
            };
            let line = Border::new()
                .height(row_h - 4.0)
                .margin(Thickness::xy(0.0, 2.0))
                .corner_radius(p.btn_radius)
                .background(color(fill, 1.0))
                .content(
                    Grid::new()
                        .columns([GridLength::STAR, GridLength::Pixel(BTN + 8.0)])
                        .children((open, Border::new().grid_column(1).content(more))),
                );
            keyed(r.id.clone(), line)
        });
        let head = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .margin(Thickness::new(12.0, 0.0, 4.0, 4.0))
            .children((
                strong(p, "Roadmaps", 15.0).vertical_alignment(VerticalAlignment::Center),
                glyph(p, "\u{E710}", 14.0, false)
                    .grid_column(1)
                    .automation_name("New roadmap")
                    .on_click(l.run(Cmd::NewRoadmap))
                    .tooltip("New roadmap (Ctrl+Shift+N)"),
            ));
        let [_, top, _, _] = p.theme.insets();
        let y = top + 4.0 + if docked(p.theme) { 4.0 } else { 0.0 };
        let most = a.view_size().1 - y - 12.0;
        let h = (maps.len() as f64 * row_h + BTN + 24.0 + 2.0 * p.edge_w).min(most);
        let at = Rect::new(16.0, y, MAPS_W, h.max(120.0));
        let list = StackPanel::new().keyed_children(rows.collect::<Vec<_>>());
        let v = put(panel(p), at.x, at.y)
            .width(at.w)
            .height(at.h)
            .padding(8.0)
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::STAR])
                    .children((head, ScrollViewer::new().grid_row(1).content(list))),
            );
        (v, at)
    }

    /// The themes to pick from, each with a small picture of it.
    fn themes_view(&self, a: &App) -> (Border, Rect) {
        let (l, p) = (&self.l, &a.pal);
        let tile = |t: Theme| -> View {
            let on = t == p.theme;
            let words = if on { strong } else { txt };
            let b = Button::new()
                .style(ButtonStyle::Subtle)
                .width(TILE_W)
                .height(TILE_H)
                .padding(0.0)
                .automation_name(format!("Theme: {}", t.name()))
                .on_click(l.run(Cmd::SetTheme(t)))
                .content(StackPanel::new().spacing(6.0).children((
                    theme_picture(t),
                    words(p, t.name(), 13.0).text_alignment(TextAlignment::Center),
                )));
            if on {
                b.background(color(mix(p.select, p.panel, 0.25), 1.0))
                    .into()
            } else {
                b.into()
            }
        };
        let [studio, nodes, sketch, bold] = Theme::ALL.map(tile);
        let pair = |a: View, b: View| {
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(6.0)
                .children(vec![a, b])
        };
        let head = if p.theme == Theme::Sketch { 34.0 } else { 28.0 };
        let w = 2.0 * TILE_W + 6.0 + 20.0 + 2.0 * p.edge_w;
        let h = 2.0 * TILE_H + 12.0 + head + 20.0 + 2.0 * p.edge_w;
        let [_, top, _, _] = p.theme.insets();
        let y = top + 4.0 + if docked(p.theme) { 4.0 } else { 0.0 };
        let vw = a.view_size().0;
        let at = Rect::new((vw - w - 12.0 - CAPTION_W * 0.5).max(8.0), y, w, h);
        let v = put(panel(p), at.x, at.y)
            .width(at.w)
            .height(at.h)
            .padding(10.0)
            .content(
                StackPanel::new().spacing(6.0).children((
                    strong(p, "Theme", 15.0)
                        .height(head)
                        .margin(Thickness::new(6.0, 0.0, 0.0, 0.0)),
                    pair(studio, nodes),
                    pair(sketch, bold),
                )),
            );
        (v, at)
    }

    // ---------- The canvas ----------

    /// What takes the pointer and the keys on the canvas.
    fn surface(&self, a: &App) -> View {
        let l = &self.l;
        let mods = |m: InputModifiers| Mods {
            ctrl: m.contains(InputModifiers::CONTROL),
            shift: m.contains(InputModifiers::SHIFT),
        };
        let down = {
            let l = l.clone();
            move |e: PointerEventInfo| {
                l.origin.set((e.window_x - e.x, e.window_y - e.y));
                let b = if e.is_right_button_pressed {
                    Press::Right
                } else if e.is_middle_button_pressed {
                    Press::Middle
                } else {
                    Press::Left
                };
                l.act(|a| a.press((e.x, e.y), b, mods(e.modifiers)));
            }
        };
        let moved = {
            let l = l.clone();
            move |e: PointerEventInfo| {
                l.origin.set((e.window_x - e.x, e.window_y - e.y));
                l.act(|a| a.motion((e.x, e.y)));
            }
        };
        let up = {
            let l = l.clone();
            move |e: PointerEventInfo| l.act(|a| a.release((e.x, e.y)))
        };
        // Windows took the pointer away: as if it was let go where it last was.
        let lost = {
            let l = l.clone();
            move || l.act(|a| a.release(a.pointer))
        };
        let left = {
            let l = l.clone();
            move |_: PointerEventInfo| l.act(App::leave)
        };
        let key = {
            let l = l.clone();
            RoutedCallback::new(move |k: KeyEventInfo| {
                !k.modifiers.contains(InputModifiers::ALT)
                    && l.act(|a| a.key(k.key.0, mods(k.modifiers)))
            })
        };
        let dropped = {
            let (l, hwnd) = (l.clone(), self.hwnd);
            move |d: DroppedData| {
                let DroppedData::StorageItems(items) = d else {
                    return;
                };
                let files: Vec<PathBuf> = items.iter().map(|i| PathBuf::from(&i.path)).collect();
                let (ox, oy) = l.origin.get();
                let at = win::pointer_in(hwnd).map(|(x, y)| (x - ox, y - oy));
                l.act(|a| {
                    let (x, y) = at.unwrap_or(a.pointer);
                    let at = a.cam.world(x, y);
                    a.add_images(&files, at, None);
                });
            }
        };
        let cursor = match a.cursor {
            Cursor::Arrow => InputSystemCursorShape::Arrow,
            Cursor::Hand => InputSystemCursorShape::Hand,
            Cursor::Move => InputSystemCursorShape::SizeAll,
            Cursor::Cross => InputSystemCursorShape::Cross,
            Cursor::No => InputSystemCursorShape::UniversalNo,
            Cursor::Resize(Handle::N | Handle::S) => InputSystemCursorShape::SizeNorthSouth,
            Cursor::Resize(Handle::E | Handle::W) => InputSystemCursorShape::SizeWestEast,
            Cursor::Resize(Handle::NE | Handle::SW) => {
                InputSystemCursorShape::SizeNortheastSouthwest
            }
            Cursor::Resize(_) => InputSystemCursorShape::SizeNorthwestSoutheast,
        };
        let b = Border::new()
            .element_ref(&self.surface)
            .automation_name("Roadmap canvas")
            // See-through, but still there for the pointer.
            .background(Color::argb(0, 255, 255, 255))
            .is_tab_stop(true)
            .allow_focus_on_interaction(true)
            .capture_pointer_on_press(true)
            .pointer_cursor(cursor)
            .drop_policy(
                DragDropPolicy::new().storage_items(DragDropAction::new(DragDropOperation::Copy)),
            )
            .on_pointer_pressed(down)
            .on_pointer_moved(moved)
            .on_pointer_released(up)
            .on_pointer_exited(left)
            .on_pointer_capture_lost(lost)
            .on_preview_key_down(key)
            .on_drop(dropped)
            .content(self.canvas.clone());
        if a.menu.is_empty() {
            b.into()
        } else {
            b.menu(l.menu(&a.menu))
        }
    }

    /// Everything placed over the canvas where the cards (or the pointer) are.
    fn overlay(&self, a: &mut App) -> Grid {
        let mut floats = vec![];
        let mut parts: Vec<KeyedView> = vec![];
        if let (Some(r), Some(e)) = (a.editor_rect(), &a.editor)
            && let Some(it) = a.doc.item(&e.id)
        {
            let which = if e.in_body { "edit text" } else { "edit title" };
            parts.push(keyed(which, self.editor_view(a, e, it, &r)));
        }
        if let Some(b) = a.bar() {
            let bars = self.bar_view(a, &b, &mut floats).into_iter();
            parts.extend(bars.zip(["bar", "more"]).map(|(v, k)| keyed(k, v)));
        }
        if let Some(s) = &a.spot {
            let (v, r) = self.spot_view(a, s);
            parts.push(keyed("spot", v));
            floats.push(r);
        }
        let open = match a.panel {
            Some(Panel::Maps) => Some(self.maps_view(a)),
            Some(Panel::Themes) => Some(self.themes_view(a)),
            None => None,
        };
        if let Some((v, r)) = open {
            parts.push(keyed("panel", v));
            floats.push(r);
        }
        let (w, h) = a.view_size();
        if let Some((text, Some((x, y)), _)) = &self.tip {
            let p = &a.pal;
            let tip = panel(p)
                .corner_radius(p.btn_radius.min(6.0))
                .border_thickness(p.edge_w.min(2.0))
                .padding(Thickness::new(8.0, 4.0, 8.0, 5.0))
                .is_hit_test_visible(false)
                .content(txt(p, text, 12.0));
            let x = x.min(w - label(text, 12.0, false, None).w - 30.0).max(8.0);
            parts.push(keyed("tip", put(tip, x, y + 22.0)));
        }
        // The panels at the edges.
        floats.extend(rail_rect(a.pal.theme, w, h));
        if a.pal.theme != Theme::Nodes {
            floats.push(Rect::new(w - 16.0 - ZOOM_W, h - 62.0, ZOOM_W, 46.0));
        }
        if a.pal.theme == Theme::Sketch && a.view_size().0 >= SKETCH_WIDE {
            let plan = progress::plan(&a.doc);
            let t = quiet(&a.pal, plan.summary(), 14.0).is_hit_test_visible(false);
            let t = Border::new().is_hit_test_visible(false).content(t);
            parts.push(keyed("progress", put(t, 24.0, h - 46.0)));
        }
        if a.floats != floats {
            a.floats = floats;
            self.l.canvas.invalidate();
        }
        Grid::new().keyed_children(parts)
    }

    /// Editing a card in place: a text box over its title, or over the text under it, as
    /// big as it is on the card.
    fn editor_view(&self, a: &App, e: &Editor, it: &Item, r: &Rect) -> Border {
        let (l, p, z) = (&self.l, &a.pal, a.cam.zoom);
        let body = e.in_body;
        let (text, style) = match (body, e.kind) {
            (true, _) => (&e.body, Style::Body),
            (_, CardKind::Title) => (&e.title, Style::Title),
            _ => (&e.title, Style::Head),
        };
        // Where the text is on the card, and how much of it the card has room for.
        let (lines, shown) = space::shown_lines(it);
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
        let all = crate::text::lines(style, text, wide);
        let more = all.count() > if body { shown } else { lines };
        // Text boxes' letters are always 14 high; a Viewbox scales them to the card's.
        let (ly, lk) = (l.clone(), l.clone());
        let t = TextBox::new()
            .element_ref(if body { &self.body } else { &self.title })
            .automation_name(if body { BODY } else { TITLE })
            .text(text)
            .placeholder_text(if body { "Add some text" } else { "Title" })
            .text_wrapping(TextWrapping::Wrap)
            .accepts_return(body)
            .text_alignment(if rtl {
                TextAlignment::Right
            } else {
                TextAlignment::Left
            })
            .width(wide * 14.0 / style.size_for(rtl))
            .on_text_changed(move |s: Rc<str>| l_typed(&ly, body, &s));
        let keys = RoutedCallback::new(move |k: KeyEventInfo| {
            let ctrl = k.modifiers.contains(InputModifiers::CONTROL);
            lk.act(|a| {
                match k.key {
                    VirtualKey::ESCAPE => a.close_editor(),
                    VirtualKey::ENTER if ctrl => a.close_editor(),
                    VirtualKey::ENTER if !body => a.title_entered(),
                    VirtualKey::TAB if body => a.asks.push(Ask::FocusTitle { all: false }),
                    VirtualKey::TAB => {
                        if a.editor
                            .as_ref()
                            .is_some_and(|e| e.kind == CardKind::Description)
                        {
                            a.asks.push(Ask::FocusBody);
                        }
                    }
                    _ => return false,
                }
                true
            })
        });
        let words = Viewbox::new()
            .stretch(Stretch::Uniform)
            .width(wide * z)
            .horizontal_alignment(HorizontalAlignment::Left)
            .content(t);
        if !more {
            return put(Border::new(), r.x + x * z, r.y + y * z)
                .on_preview_key_down(keys)
                .content(words);
        }
        // More than the card shows: the box reaches past it, on a piece of its own.
        let fill = a.editor_face().map_or(p.card, |f| editor_fill(&f, e));
        let (edge, room) = (2.0, 6.0);
        put(Border::new(), r.x, r.y + y * z - edge - room)
            .width(r.w)
            .corner_radius(p.btn_radius.min(8.0))
            .background(color(fill, 1.0))
            .border_brush(color(p.select, 1.0))
            .border_thickness(edge)
            .padding(Thickness::new(x * z - edge, room, 0.0, room + 2.0))
            .on_preview_key_down(keys)
            .content(words)
    }

    // ---------- The toolbar over the selection ----------

    fn bar_view(&self, a: &App, b: &Bar, floats: &mut Vec<Rect>) -> Vec<View> {
        let (l, p) = (&self.l, &a.pal);
        let btn = |glyph: &str, tip: &str, c: Cmd, on: bool| -> View {
            let t = self::glyph(p, glyph, 16.0, on);
            t.automation_name(tip).on_click(l.run(c)).tooltip(tip)
        };
        let more = |what: BarMore| {
            l.on(move |a| {
                a.more = if a.more == what {
                    BarMore::Nothing
                } else {
                    what
                }
            })
        };
        let many = b.count > 1;
        let mut row: Vec<View> = vec![];
        // How wide the row is; its parts are all of known sizes.
        let mut w = 0.0;
        if many {
            row.push(
                quiet(p, format!("{} cards", b.count), 12.0)
                    .width(64.0)
                    .text_alignment(TextAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .into(),
            );
            w += 66.0;
        }
        if b.tickable {
            let tip = if b.done {
                "Mark as not done"
            } else {
                "Mark as done"
            };
            row.push(btn("\u{E73E}", tip, Cmd::ToggleDone, b.done));
        }
        let dot = match b.color.as_deref() {
            Some("") => mix(p.fg, p.panel, 0.25),
            Some(c) => p.color(c),
            None => mix(p.fg, p.panel, 0.5),
        };
        row.push(
            tool(p, swatch(p, dot, false), a.more == BarMore::Colors)
                .automation_name("Colour")
                .on_click(more(BarMore::Colors))
                .tooltip("Colour"),
        );
        if many {
            row.push(
                tool(p, align_icon(p, "left"), a.more == BarMore::Align)
                    .automation_name("Line up")
                    .on_click(more(BarMore::Align))
                    .tooltip("Line up"),
            );
        }
        if many || b.whole {
            let (tip, c) = if b.whole {
                ("Ungroup (Ctrl+Shift+G)", Cmd::Ungroup)
            } else {
                ("Group (Ctrl+G)", Cmd::Group)
            };
            row.push(btn("\u{F168}", tip, c, b.whole));
        }
        if b.locked {
            row.push(btn("\u{E72E}", "Unlock (Ctrl+L)", Cmd::ToggleLock, true));
        }
        row.push(btn("\u{E8C8}", "Duplicate (Ctrl+D)", Cmd::Duplicate, false));
        row.push(btn("\u{E74D}", "Delete (Del)", Cmd::Delete, false));
        row.push(
            glyph(p, "\u{E712}", 16.0, false)
                .automation_name("More")
                .menu(l.menu(&a.card_menu())),
        );
        let buttons = row.len() - many as usize;
        // Around the buttons: 4 of room, and the panel's edge.
        let round = 2.0 * (4.0 + p.edge_w);
        w += buttons as f64 * (BTN + 2.0) - 2.0 + round;
        let h = BTN + round;
        let Some((x, y)) = a.bar_spot(w, h) else {
            return vec![];
        };
        let place = |row: Vec<View>, x: f64, y: f64, w: f64| -> View {
            put(panel(p), x, y)
                .padding(4.0)
                .width(w)
                .height(h)
                .content(row_of(row))
                .into()
        };
        floats.push(Rect::new(x, y, w, h));
        let mut out = vec![place(row, x, y, w)];
        let second: Vec<View> = match a.more {
            BarMore::Nothing => return out,
            BarMore::Colors => std::iter::once(("", "No colour", None))
                .chain(COLORS.iter().map(|c| (c.0, c.1, Some(p.color(c.0)))))
                .map(|(id, name, c)| {
                    let on = b.color.as_deref() == Some(id);
                    let c = c.unwrap_or(mix(p.fg, p.panel, 0.25));
                    tool(p, swatch(p, c, on), false)
                        .automation_name(name)
                        .on_click(l.run(Cmd::SetColor(id)))
                        .tooltip(name)
                })
                .collect(),
            BarMore::Align => ALIGNS
                .iter()
                .map(|(how, tip)| {
                    tool(p, align_icon(p, how), false)
                        .automation_name(*tip)
                        .on_click(l.run(Cmd::Align(how)))
                        .tooltip(*tip)
                })
                .collect(),
        };
        let w2 = second.len() as f64 * (BTN + 2.0) - 2.0 + round;
        // Above the toolbar, or below when there's no room there.
        let y2 = if y > h + 12.0 + p.theme.insets()[1] {
            y - h - 6.0
        } else {
            y + h + 6.0
        };
        let x2 = x.min(a.view_size().0 - w2 - 8.0).max(8.0);
        floats.push(Rect::new(x2, y2, w2, h));
        out.push(place(second, x2, y2, w2));
        out
    }

    // ---------- Spotlight ----------

    fn spot_view(&self, a: &App, s: &Spot) -> (Border, Rect) {
        let (l, p) = (&self.l, &a.pal);
        let mut rows: Vec<View> = vec![];
        let (mut tall, mut section) = (0.0, "");
        for (n, r) in s.rows.iter().enumerate() {
            if r.section != section {
                section = r.section;
                rows.push(
                    quiet(p, section, 12.0)
                        .height(26.0)
                        .padding(Thickness::new(12.0, 7.0, 0.0, 0.0))
                        .into(),
                );
                tall += 26.0;
            }
            let mut words: Vec<View> = vec![
                txt(p, &r.title, 14.0)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .into(),
            ];
            if !r.sub.is_empty() {
                words.push(quiet(p, &r.sub, 12.0).into());
            }
            let h = match (r.sub.is_empty(), p.theme) {
                (true, _) => 38.0,
                (_, Theme::Sketch) => 58.0,
                _ => 50.0,
            };
            tall += h;
            let line = Grid::new()
                .columns([GridLength::Pixel(36.0), GridLength::STAR, GridLength::Auto])
                .children((
                    icon(r.icon, 16.0).horizontal_alignment(HorizontalAlignment::Left),
                    StackPanel::new()
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .children(words),
                    quiet(p, r.keys, 12.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(2),
                ));
            let b = Button::new()
                .style(ButtonStyle::Subtle)
                .height(h - 2.0)
                .margin(Thickness::xy(0.0, 1.0))
                .padding(Thickness::xy(12.0, 0.0))
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .vertical_content_alignment(VerticalAlignment::Center)
                .automation_name(&r.title)
                .on_click(l.on(move |a| a.spot_run(n)))
                .content(line);
            rows.push(if n == s.on {
                b.background(color(mix(p.fg, p.panel, 0.09), 1.0)).into()
            } else {
                b.into()
            });
        }
        let (vw, vh) = a.view_size();
        // Room for the list as it is before anything's typed, so it doesn't jump.
        let [_, ceiling, _, _] = p.theme.insets();
        let most = 430.0f64.min(vh - ceiling - 16.0);
        let list = tall.min(most - 68.0).max(40.0);
        let h = list + 68.0;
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
        let (lt, lk) = (l.clone(), l.clone());
        let keys = RoutedCallback::new(move |k: KeyEventInfo| {
            lk.act(|a| {
                match k.key {
                    VirtualKey::DOWN => a.spot_move(1),
                    VirtualKey::UP => a.spot_move(-1),
                    VirtualKey::ESCAPE => a.close_spot(),
                    VirtualKey::ENTER => {
                        if let Some(n) = a.spot.as_ref().map(|s| s.on) {
                            a.spot_run(n);
                        }
                    }
                    _ => return false,
                }
                true
            })
        });
        let hint = if s.rows.iter().any(|r| r.section == "Actions") {
            "Name a new card, or find one"
        } else {
            "Name the next card, or find one to connect to"
        };
        let view = put(panel(p), left, top)
            .width(SPOT_W)
            .height(h)
            .padding(8.0)
            .on_preview_key_down(keys)
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::STAR])
                    .row_spacing(6.0)
                    .children((
                        TextBox::new()
                            .element_ref(&self.spot)
                            .text(&s.text)
                            .placeholder_text(hint)
                            .on_text_changed(move |s: Rc<str>| lt.act(|a| a.spot_typed(&s))),
                        ScrollViewer::new()
                            .grid_row(1)
                            .content(StackPanel::new().children(rows)),
                    )),
            );
        (view, Rect::new(left, top, SPOT_W, h))
    }

    // ---------- The tools ----------

    /// The button for a tool, `k` across.
    fn pick(&self, a: &App, t: Tool, k: f64) -> View {
        let (g, tip) = match t {
            Tool::Select => ("\u{E8B0}", "Select and move (V)"),
            Tool::Hand => ("\u{E7C2}", "Look around (H)"),
            Tool::Cut => ("\u{E8C6}", "Cut connections (C)"),
        };
        self.button(a, g, tip, Cmd::SetTool(t), k, a.tool == t, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&self, a: &App, g: &str, tip: &str, c: Cmd, k: f64, on: bool, can: bool) -> View {
        glyph(&a.pal, g, 17.0, on)
            .width(k)
            .height(k)
            .is_enabled(can)
            .automation_name(tip)
            .on_click(self.l.run(c))
            .tooltip(tip)
    }

    /// The button that adds a card: a plus, or with its name when it's `wide`.
    fn add(&self, a: &App, wide: f64, k: f64) -> View {
        let p = &a.pal;
        let plus = icon("\u{E710}", 15.0).foreground(color(p.on_add, 1.0));
        let content: View = if wide > k {
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(9.0)
                .children((
                    plus,
                    strong(p, "Add card", 14.0)
                        .foreground(color(p.on_add, 1.0))
                        .vertical_alignment(VerticalAlignment::Center),
                ))
                .into()
        } else {
            plus.into()
        };
        let b = Button::new()
            .style(ButtonStyle::Accent)
            .width(wide)
            .height(k)
            .padding(0.0)
            .automation_name("Add card")
            .on_click(self.l.run(Cmd::AddCard))
            .content(content);
        // Its box has an edge already.
        let b = if p.theme == Theme::Bold {
            Border::new()
                .margin(-3.0)
                .content(b.width(wide + 6.0).height(k + 6.0))
                .into()
        } else {
            View::from(b)
        };
        Border::new()
            .width(wide)
            .height(k)
            .content(b)
            .tooltip("Add a card (Space)")
    }

    /// Undo and redo.
    fn back_forth(&self, a: &App, k: f64) -> [View; 2] {
        let (undo, redo) = (a.can_undo(), a.can_redo());
        [
            self.button(a, "\u{E7A7}", "Undo (Ctrl+Z)", Cmd::Undo, k, false, undo),
            self.button(a, "\u{E7A6}", "Redo (Ctrl+Y)", Cmd::Redo, k, false, redo),
        ]
    }

    fn picture_button(&self, a: &App, k: f64) -> View {
        self.button(a, "\u{E8B9}", "Add pictures", Cmd::AddImage, k, false, true)
    }

    /// The tools over the canvas, where the theme has them there.
    fn rail(&self, a: &App) -> Option<View> {
        let p = &a.pal;
        let (w, h) = a.view_size();
        match p.theme {
            Theme::Studio => {
                let k = studio_tool(h);
                let mut tools = vec![
                    self.add(a, k, k),
                    self.pick(a, Tool::Select, k),
                    self.pick(a, Tool::Hand, k),
                    self.pick(a, Tool::Cut, k),
                    self.picture_button(a, k),
                    Border::new()
                        .height(1.0)
                        .margin(Thickness::xy(4.0, 3.0))
                        .background(color(p.panel_edge, 1.0))
                        .into(),
                ];
                tools.extend(self.back_forth(a, k));
                let r = rail_rect(p.theme, w, h)?;
                let v = put(panel(p), r.x, r.y)
                    .width(r.w)
                    .height(r.h)
                    .padding(6.0)
                    .content(StackPanel::new().spacing(2.0).children(tools));
                Some(v.into())
            }
            Theme::Bold => {
                let k = 46.0;
                let mut tools = vec![
                    self.add(a, bold_add(w), k),
                    self.pick(a, Tool::Select, k),
                    self.pick(a, Tool::Hand, k),
                    self.pick(a, Tool::Cut, k),
                    self.picture_button(a, k),
                ];
                tools.extend(self.back_forth(a, k));
                let r = rail_rect(p.theme, w, h)?;
                let v = put(panel(p), r.x, r.y).width(r.w).height(r.h);
                Some(v.content(row_of(tools).spacing(0.0)).into())
            }
            Theme::Sketch if w < SKETCH_WIDE => {
                let r = rail_rect(p.theme, w, h)?;
                Some(put(self.sketch_tools(a), r.x, r.y).into())
            }
            _ => None,
        }
    }

    /// Sketchbook's tools: at the top, or at the bottom of a narrow window.
    fn sketch_tools(&self, a: &App) -> Border {
        let k = 40.0;
        let mut tools = vec![
            self.pick(a, Tool::Select, k),
            self.pick(a, Tool::Hand, k),
            self.add(a, k, k),
            self.button(
                a,
                "\u{E8D2}",
                "Add a title (Ctrl+Shift+M)",
                Cmd::AddTitle,
                k,
                false,
                true,
            ),
            self.picture_button(a, k),
            self.pick(a, Tool::Cut, k),
        ];
        tools.extend(self.back_forth(a, k));
        panel(&a.pal)
            .width(SKETCH_W)
            .height(50.0)
            .padding(4.0)
            .vertical_alignment(VerticalAlignment::Center)
            .content(row_of(tools))
    }

    /// Node studio's bar under the canvas.
    fn bottom_bar(&self, a: &App) -> View {
        let p = &a.pal;
        let k = TOOL - 2.0;
        let left = row_of(vec![
            self.add(a, ADD_W, k),
            divider(p),
            self.pick(a, Tool::Select, k),
            self.pick(a, Tool::Hand, k),
            self.pick(a, Tool::Cut, k),
            self.picture_button(a, k),
        ]);
        let mut right: Vec<View> = self.back_forth(a, k).into();
        right.push(divider(p));
        right.extend(self.zoom_buttons(a));
        Border::new()
            .grid_row(2)
            .height(56.0)
            .padding(Thickness::xy(12.0, 0.0))
            .background(color(p.panel, 1.0))
            .content(
                Grid::new().children((
                    left.vertical_alignment(VerticalAlignment::Center)
                        .horizontal_alignment(HorizontalAlignment::Left),
                    row_of(right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .horizontal_alignment(HorizontalAlignment::Right),
                )),
            )
            .into()
    }

    fn zoom_buttons(&self, a: &App) -> Vec<View> {
        let (l, p) = (&self.l, &a.pal);
        let b = |g: &str, tip: &str, c: Cmd| -> View {
            glyph(p, g, 14.0, false)
                .automation_name(tip)
                .on_click(l.run(c))
                .tooltip(tip)
        };
        vec![
            b("\u{E738}", "Zoom out (Ctrl+-)", Cmd::ZoomOut),
            Button::new()
                .style(ButtonStyle::Subtle)
                .height(BTN)
                .width(ZOOM_W - 3.0 * (BTN + 2.0) - 8.0 - 2.0 * p.edge_w)
                .padding(0.0)
                .automation_name("Zoom and view")
                .content(txt(p, format!("{:.0}%", a.cam.zoom * 100.0), 13.0))
                .menu(l.menu(&a.view_menu())),
            b("\u{E710}", "Zoom in (Ctrl++)", Cmd::ZoomIn),
            b("\u{E9A6}", "Zoom to fit (Ctrl+0)", Cmd::ZoomFit),
        ]
    }

    fn view_controls(&self, a: &App) -> View {
        let p = &a.pal;
        panel(p)
            .width(ZOOM_W)
            .height(46.0)
            .padding(5.0 - p.edge_w)
            .margin(Thickness::new(0.0, 0.0, 16.0, 16.0))
            .horizontal_alignment(HorizontalAlignment::Right)
            .vertical_alignment(VerticalAlignment::Bottom)
            .content(row_of(self.zoom_buttons(a)))
            .into()
    }

    fn toast_view(&self, a: &App, t: &Toast) -> View {
        let (l, p) = (&self.l, &a.pal);
        let mut row: Vec<View> = vec![
            txt(p, &t.text, 14.0)
                .vertical_alignment(VerticalAlignment::Center)
                .margin(Thickness::xy(8.0, 0.0))
                .max_width(560.0)
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        ];
        if t.undo {
            row.push(
                Button::new()
                    .content("Undo")
                    .on_click(l.on(|a| {
                        a.toast = None;
                        a.run(Cmd::Undo);
                    }))
                    .into(),
            );
        }
        // Clear of what's at the bottom in this theme.
        let under = match p.theme {
            Theme::Studio | Theme::Nodes => 20.0,
            _ => 78.0,
        };
        panel(p)
            .min_height(44.0)
            .padding(Thickness::xy(8.0, 5.0))
            .margin(Thickness::new(0.0, 0.0, 0.0, under))
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Bottom)
            .content(row_of(row))
            .into()
    }

    // ---------- Dialogs ----------

    fn dialog(&self, a: &App) -> ContentDialog {
        let l = self.l.clone();
        let d = ContentDialog::new().on_closed(move |r: ContentDialogResult| {
            l.act(|a| a.dialog_closed(r == ContentDialogResult::Primary));
        });
        match &a.dialog {
            None => d.is_open(false),
            Some(Dialog::Name {
                heading,
                text,
                hint,
                ..
            }) => {
                let l = self.l.clone();
                d.is_open(true)
                    .title(heading)
                    .primary_button_text("Save")
                    .close_button_text("Cancel")
                    .default_button(ContentDialogButton::Primary)
                    .content(
                        TextBox::new()
                            .automation_name(NAME)
                            .text(text)
                            .placeholder_text(hint)
                            .width(320.0)
                            .on_text_changed(move |s: Rc<str>| l.act(|a| a.dialog_typed(&s))),
                    )
            }
            Some(Dialog::DeleteRoadmap { name, body, .. }) => d
                .is_open(true)
                .title(format!("Delete “{name}”?"))
                .primary_button_text("Delete")
                .close_button_text("Cancel")
                .default_button(ContentDialogButton::Close)
                .content(txt(&a.pal, body, 14.0).text_wrapping(TextWrapping::Wrap)),
            Some(Dialog::Shortcuts) => d
                .is_open(true)
                .title("Keyboard Shortcuts")
                .close_button_text("Close")
                .content(shortcut_list(&a.pal)),
            Some(Dialog::About) => d
                .is_open(true)
                .title("Roadmap")
                .close_button_text("Close")
                .content(StackPanel::new().spacing(6.0).children((
                    txt(
                        &a.pal,
                        "An interactive space for mapping out any project.",
                        14.0,
                    ),
                    quiet(
                        &a.pal,
                        format!("Version {} · Issa Al Jawad", env!("CARGO_PKG_VERSION")),
                        14.0,
                    ),
                ))),
        }
    }

    // ---------- Trying things out ----------

    /// Does step `n` of `ROADMAP_SCRIPT`, and prints what came of it.
    fn script_step(&mut self, n: usize, c: &ComponentContext<Self>) {
        let Some(step) = self.script.get(n).cloned() else {
            return;
        };
        let (what, rest) = step.split_once(':').unwrap_or((&step, ""));
        let v: Vec<f64> = rest
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        let none = Mods::default();
        self.l.act(|a| match (what, &v[..]) {
            ("drag", [x, y, dx, dy]) => {
                a.press((*x, *y), Press::Left, none);
                a.motion((x + dx / 2.0, y + dy / 2.0));
                a.motion((x + dx, y + dy));
                a.release((x + dx, y + dy));
            }
            // Leaves the button down, to look at a drag halfway.
            ("hold", [x, y, dx, dy]) => {
                a.press((*x, *y), Press::Left, none);
                a.motion((x + dx, y + dy));
            }
            ("point", [x, y]) => a.motion((*x, *y)),
            ("right", [x, y]) => {
                a.press((*x, *y), Press::Right, none);
                a.release((*x, *y));
            }
            ("select", ns) => {
                let ids = ns.iter().filter_map(|n| a.doc.items.get(*n as usize));
                let ids = ids.map(|i| i.id.clone()).collect();
                a.set_picked(ids);
            }
            ("key", [k]) => {
                a.key(*k as u32, none);
            }
            ("row", [k]) => a.spot_run(*k as usize),
            ("more", _) => {
                a.more = if rest == "align" {
                    BarMore::Align
                } else {
                    BarMore::Colors
                };
                a.refresh = true;
            }
            ("open", [k]) => {
                let id = a.store.roadmaps.get(*k as usize).map(|r| r.id.clone());
                if let Some(id) = id {
                    a.open_roadmap(&id);
                }
            }
            ("do", _) => {
                let cmd = match rest {
                    "edit" => Cmd::Edit,
                    "rename" => Cmd::Rename,
                    "group" => Cmd::Group,
                    "undo" => Cmd::Undo,
                    "tidy" => Cmd::Tidy,
                    "fit" => Cmd::ZoomFit,
                    "new" => Cmd::NewRoadmap,
                    "delete" => Cmd::Delete,
                    "delete-roadmap" => Cmd::DeleteRoadmap(a.doc.id.clone()),
                    "shortcuts" => Cmd::Shortcuts,
                    "about" => Cmd::About,
                    "maps" => Cmd::Show(Panel::Maps),
                    "themes" => Cmd::Show(Panel::Themes),
                    "cut-tool" => Cmd::SetTool(Tool::Cut),
                    _ => return println!("no such command: {rest}"),
                };
                a.run(cmd);
            }
            ("body", _) if a.editor.as_ref().is_some_and(|e| e.kind != CardKind::Title) => {
                a.asks.push(Ask::FocusBody)
            }
            ("theme", _) => a.run(Cmd::SetTheme(Theme::of(rest))),
            ("close", _) => {}
            _ => println!("no such step: {step}"),
        });
        {
            let a = self.l.app.borrow();
            let d = &a.doc;
            println!(
                "{step} -> {} cards, {} wires, {} groups, picked {:?}, zoom {:.2}",
                d.items.len(),
                d.links().len(),
                d.groups.len(),
                a.picked(),
                a.cam.zoom
            );
        }
        if what == "close" {
            let _ = c.close_window();
        } else {
            self.script_timer = Some(c.set_timeout(Duration::from_millis(500), Msg::Script(n + 1)));
        }
    }
}

const ADD_W: f64 = 122.0;
const ZOOM_W: f64 = 190.0;
/// Sketchbook's tools, and how wide a window has to be to have them at the top.
const SKETCH_W: f64 = 8.0 * 40.0 + 7.0 * 2.0 + 10.0;
const SKETCH_WIDE: f64 = 900.0;

/// How wide Bold blocks' "Add card" is in a canvas `w` wide.
fn bold_add(w: f64) -> f64 {
    if w < 720.0 { 46.0 } else { ADD_W + 20.0 }
}

/// How big Studio's tools are in a canvas `h` high.
fn studio_tool(h: f64) -> f64 {
    if h < 540.0 { BTN } else { TOOL }
}

/// Where the tools are over the canvas, in themes that have them there.
fn rail_rect(t: Theme, w: f64, h: f64) -> Option<Rect> {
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
fn maps(a: &App) -> Vec<&Roadmap> {
    let all = a.store.roadmaps.iter();
    all.map(|r| if r.id == a.doc.id { &a.doc } else { r })
        .collect()
}

/// The menu of one of the roadmaps.
fn map_menu(id: &str) -> [Row; 4] {
    let id = || id.to_string();
    [
        Row::Do("Rename…".into(), Cmd::RenameRoadmap(id())),
        Row::Do("Duplicate".into(), Cmd::DuplicateRoadmap(id())),
        Row::Line,
        Row::Do("Delete…".into(), Cmd::DeleteRoadmap(id())),
    ]
}

/// A small bar with `part` of it filled in.
fn progress_bar(p: &Palette, part: f64, before: f64) -> View {
    let bold = p.theme == Theme::Bold;
    let (w, h) = (44.0, if bold { 10.0 } else { 4.0 });
    let rad = if bold { 0.0 } else { 2.0 };
    let fill = if part >= 1.0 { p.done } else { p.accent };
    Border::new()
        .width(w)
        .height(h)
        .corner_radius(rad)
        .margin(Thickness::new(before, 0.0, 2.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .background(color(mix(p.fg, p.panel, 0.18), 1.0))
        .border_brush(color(p.fg, 1.0))
        .border_thickness(if bold { 2.0 } else { 0.0 })
        .content(
            Border::new()
                .width(((w - if bold { 4.0 } else { 0.0 }) * part.clamp(0.0, 1.0)).max(0.0))
                .corner_radius(rad)
                .horizontal_alignment(HorizontalAlignment::Left)
                .background(color(fill, 1.0)),
        )
        .into()
}

/// A little roadmap drawn in theme `t`: a title, and a step that's next and one that isn't.
fn theme_picture(t: Theme) -> View {
    let p = Palette::of(t);
    let (w, h) = (142.0, 84.0);
    let mut out: Vec<View> = vec![];
    let mut block = |x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgb, edge: Option<(Rgb, f64)>| {
        let b = Rectangle::new().width(w).height(h).fill(color(c, 1.0));
        let b = match edge {
            Some((c, w)) => b.stroke(color(c, 1.0)).stroke_thickness(w),
            None => b,
        };
        let b = b.radius_x(r).radius_y(r);
        out.push(b.canvas_left(x).canvas_top(y).into());
    };
    let (r, line) = (
        p.theme.card_radius().min(5.0),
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
    let round = if t == Theme::Bold { 0.0 } else { 8.0 };
    Border::new()
        .width(w)
        .height(h)
        .corner_radius(round)
        .background(color(p.canvas, 1.0))
        .border_brush(color(p.panel_edge, 1.0))
        .border_thickness(1.0)
        .content(Canvas::new().width(w).height(h).children(out))
        .into()
}

/// A dot of colour, ringed when it's the one in use.
fn swatch(p: &Palette, c: Rgb, on: bool) -> Ellipse {
    let e = Ellipse::new().width(18.0).height(18.0).fill(color(c, 1.0));
    if on {
        e.stroke(color(p.fg, 0.9)).stroke_thickness(2.0)
    } else {
        e.stroke(color(p.fg, 0.2)).stroke_thickness(1.0)
    }
}

/// The colour under the text being edited.
fn editor_fill(f: &Face, e: &Editor) -> Rgb {
    match f.shape {
        Shape::Node(head) if !e.in_body && e.kind == CardKind::Description => head,
        _ => f.fill,
    }
}

fn l_typed(l: &Link, body: bool, s: &str) {
    l.act(|a| a.typed(body, s));
}

fn shortcut_list(p: &Palette) -> View {
    const LIST: [(&str, &[(&str, &str)]); 3] = [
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
    let mut rows: Vec<View> = vec![];
    for (section, items) in LIST {
        rows.push(
            strong(p, section, 14.0)
                .margin(Thickness::new(0.0, 10.0, 0.0, 4.0))
                .into(),
        );
        for (what, keys) in items {
            let keys = quiet(p, keys, 13.0).grid_column(1);
            rows.push(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .margin(Thickness::new(0.0, 3.0, 16.0, 3.0))
                    .children((txt(p, what, 13.0), keys))
                    .into(),
            );
        }
    }
    ScrollViewer::new()
        .width(400.0)
        .max_height(440.0)
        .content(StackPanel::new().children(rows))
        .into()
}
