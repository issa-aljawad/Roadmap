//! What screen readers are told (through AccessKit): the canvas with its cards, every
//! control, what's typed, and where the keys are; and doing what they ask for.

use super::pen::{Act, Zone};
use super::tab::{find, name_of};
use super::ui::{Focus, Ui, keys_shown};
use crate::app::{Cmd, Dialog, Row, shown_name};
use crate::gfx::Rect;
use crate::look::SHORTCUTS;
use crate::model::CardKind;
use crate::progress;
use accesskit::{
    Action, ActionData, ActionRequest, Affine, HasPopup, Live, Node, NodeId, Role, TextDirection,
    TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use std::hash::{DefaultHasher, Hash, Hasher};
use unicode_segmentation::UnicodeSegmentation;

const WINDOW: NodeId = NodeId(1);
const CANVAS: NodeId = NodeId(2);
const DIALOG: NodeId = NodeId(3);
const FIELD: NodeId = NodeId(4);
const TOAST: NodeId = NodeId(5);
const PROGRESS: NodeId = NodeId(6);
const FOUND: NodeId = NodeId(7);
/// The open menus, from the first.
const MENUS: u64 = 100;
/// The pieces of the text being typed.
const RUNS: u64 = 1000;
/// The lines of the list of shortcuts.
const KEYS: u64 = 500;
/// The most letters in a piece.
const PIECE: usize = 200;

fn hashed(what: impl Hash, top: u64) -> NodeId {
    let mut h = DefaultHasher::new();
    what.hash(&mut h);
    NodeId(h.finish() >> 2 | top << 62)
}

fn card_id(id: &str) -> NodeId {
    hashed(id, 3)
}

fn zone_id(zones: &[Zone], n: usize) -> NodeId {
    let (act, nth) = name_of(zones, n);
    hashed((format!("{act:?}"), nth), 2)
}

fn node(role: Role, r: Option<&Rect>, name: &str) -> Node {
    let mut n = Node::new(role);
    if let Some(r) = r {
        n.set_bounds(accesskit::Rect::new(r.x, r.y, r.right(), r.bottom()));
    }
    if !name.is_empty() {
        n.set_label(name);
    }
    n
}

fn usable(mut n: Node) -> Node {
    n.add_action(Action::Click);
    n.add_action(Action::Focus);
    n.add_action(Action::ScrollIntoView);
    n
}

/// A piece of the text in the box: where it starts, and how long each letter is.
struct Piece {
    from: usize,
    letters: Vec<u8>,
    line: usize,
}

/// Cuts text into pieces, each on one line.
fn pieces(s: &str, lines: &[usize]) -> Vec<Piece> {
    let mut all = vec![];
    for (line, from) in lines.iter().enumerate() {
        let to = lines.get(line + 1).copied().unwrap_or(s.len());
        let mut at = *from;
        let mut letters = vec![];
        for g in s.get(at..to).unwrap_or("").graphemes(true) {
            match u8::try_from(g.len()) {
                Ok(n) => letters.push(n),
                Err(_) => letters.extend(g.chars().map(|c| c.len_utf8() as u8)),
            }
            if letters.len() >= PIECE {
                let long: usize = letters.iter().map(|n| *n as usize).sum();
                let from = at;
                at += long;
                all.push(Piece {
                    from,
                    letters,
                    line,
                });
                letters = vec![];
            }
        }
        if !letters.is_empty() || at == *from {
            all.push(Piece {
                from: at,
                letters,
                line,
            });
        }
    }
    all
}

/// The place of byte `i` of the text among its pieces.
fn place(all: &[Piece], i: usize) -> TextPosition {
    let n = all.iter().rposition(|p| p.from <= i).unwrap_or(0);
    let mut left = i - all[n].from.min(i);
    let mut at = 0;
    for l in &all[n].letters {
        if left == 0 {
            break;
        }
        left = left.saturating_sub(*l as usize);
        at += 1;
    }
    TextPosition {
        node: NodeId(RUNS + n as u64),
        character_index: at,
    }
}

impl Ui {
    /// Everything in the window, `k` pixels to a unit.
    pub fn tree(&self, k: f64) -> TreeUpdate {
        let mut nodes = vec![];
        let name = shown_name(&self.app.doc.name);
        let mut top = vec![CANVAS, PROGRESS];
        let said = self.canvas_nodes(name, &mut nodes);
        let mut n = node(Role::Label, None, "");
        n.set_value(said);
        nodes.push((PROGRESS, n));

        let (mut in_dialog, mut found) = (vec![], vec![]);
        let mut in_menus: Vec<Vec<NodeId>> = vec![];
        let reach = self.in_reach();
        let field = self.zones.iter().rposition(|z| z.act == Act::Field);
        for (i, z) in self.zones.iter().enumerate() {
            if matches!(z.act, Act::Nothing | Act::Frame(super::pen::Frame::Move)) {
                continue;
            }
            let dialog = self.app.dialog.is_some() && i >= reach;
            if z.act == Act::Field {
                if Some(i) == field && self.focus != Focus::Canvas {
                    self.field_nodes(z, &mut nodes);
                    let to = if dialog { &mut in_dialog } else { &mut top };
                    to.push(FIELD);
                }
                continue;
            }
            let id = zone_id(&self.zones, i);
            match &z.act {
                Act::Item(path) => {
                    in_menus.resize(in_menus.len().max(path.len()), vec![]);
                    in_menus[path.len() - 1].push(id);
                }
                Act::Spot(_) => found.push(id),
                _ if dialog => in_dialog.push(id),
                _ => top.push(id),
            }
            nodes.push((id, self.zone_node(z)));
        }
        if let Some(s) = &self.app.spot
            && !found.is_empty()
        {
            let mut n = node(Role::ListBox, Some(&self.list.r), "Cards");
            n.set_size_of_set(s.rows.len());
            n.set_children(found);
            nodes.push((FOUND, n));
            top.push(FOUND);
        }
        if let Some(t) = &self.app.toast {
            let mut n = node(Role::Status, None, &t.text);
            n.set_live(Live::Polite);
            nodes.push((TOAST, n));
            top.push(TOAST);
        }
        if let Some(d) = &self.app.dialog {
            self.dialog_node(d, in_dialog, &mut nodes);
            top.push(DIALOG);
        }
        for (level, rows) in in_menus.into_iter().enumerate() {
            let mut n = node(Role::Menu, None, if level == 0 { "Menu" } else { "More" });
            n.add_action(Action::Focus);
            n.set_children(rows);
            let id = NodeId(MENUS + level as u64);
            nodes.push((id, n));
            top.push(id);
        }

        let (w, h) = self.size;
        let all = Rect::new(0.0, 0.0, w, h);
        let mut n = node(Role::Window, Some(&all), &format!("{name} – Roadmap"));
        n.set_transform(Affine::scale(k));
        n.set_children(top);
        nodes.push((WINDOW, n));
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(WINDOW)),
            tree_id: TreeId::ROOT,
            focus: self.focused(field.is_some()),
        }
    }

    /// Where the keys are.
    fn focused(&self, field: bool) -> NodeId {
        if let Some(m) = &self.menu {
            let act = Act::Item(m.path.clone());
            return match find(&self.zones, &(act, 0)) {
                Some(n) => zone_id(&self.zones, n),
                None => NodeId(MENUS),
            };
        }
        if let Some(n) = self.on_now() {
            return zone_id(&self.zones, n);
        }
        if self.focus != Focus::Canvas && field {
            return FIELD;
        }
        if self.app.dialog.is_some() {
            return DIALOG;
        }
        match self.app.selected_item() {
            Some(id) if self.card_rect(&id).is_some() => card_id(&id),
            _ => CANVAS,
        }
    }

    /// The canvas and its cards; gives how far along the roadmap is.
    fn canvas_nodes(&self, name: &str, nodes: &mut Vec<(NodeId, Node)>) -> String {
        let (doc, plan) = (&self.app.doc, progress::plan(&self.app.doc));
        let mut cards: Vec<_> = (doc.items.iter().zip(&plan.cards))
            .filter_map(|(it, at)| Some((it, at, self.card_rect(&it.id)?)))
            .collect();
        cards.sort_by(|a, b| a.2.y.total_cmp(&b.2.y).then(a.2.x.total_cmp(&b.2.x)));
        let picked = self.app.picked();
        let title = |id: &str| {
            let t = doc.item(id).map_or("", |it| it.title.trim());
            if t.is_empty() { "Untitled" } else { t }.to_string()
        };
        let mut n = node(Role::ListBox, Some(&self.canvas()), name);
        n.add_action(Action::Focus);
        n.set_multiselectable();
        n.set_size_of_set(cards.len());
        n.set_children(cards.iter().map(|c| card_id(&c.0.id)).collect::<Vec<_>>());
        nodes.push((CANVAS, n));
        for (i, (it, at, r)) in cards.iter().enumerate() {
            let mut said = title(&it.id);
            if it.kind == CardKind::Image {
                said = format!("Picture: {said}");
            }
            if at.section.1 > 0 {
                said += &format!(", {} of {} done", at.section.0, at.section.1);
            } else if at.done {
                said += ", done";
            } else if at.next {
                said += ", up next";
            }
            if it.locked {
                said += ", locked";
            }
            let mut about = vec![];
            if let Some(g) = it.group.as_deref().and_then(|g| doc.group(g)) {
                about.push(format!("In {}.", g.name));
            }
            if !it.notes.trim().is_empty() {
                about.push(it.notes.trim().to_string());
            }
            let then = doc.items.iter().filter(|o| o.after.contains(&it.id));
            let then: Vec<_> = then.map(|o| title(&o.id)).collect();
            if !then.is_empty() {
                about.push(format!("Leads to {}.", then.join(", ")));
            }
            let mut n = usable(node(Role::ListBoxOption, Some(r), &said));
            n.add_action(Action::ShowContextMenu);
            n.set_selected(picked.contains(&it.id));
            n.set_position_in_set(i);
            if !about.is_empty() {
                n.set_description(about.join(" "));
            }
            nodes.push((card_id(&it.id), n));
        }
        plan.summary()
    }

    fn zone_node(&self, z: &Zone) -> Node {
        let role = match &z.act {
            Act::Item(_) => Role::MenuItem,
            Act::Spot(_) => Role::ListBoxOption,
            Act::Map(_) if !z.listed => Role::Tab,
            Act::Do(Cmd::SetTheme(_)) => Role::RadioButton,
            _ => Role::Button,
        };
        let mut n = usable(node(role, Some(&z.whole), &z.name));
        if !z.keys.is_empty() {
            n.set_keyboard_shortcut(keys_shown(&z.keys));
        }
        match (&z.act, role) {
            (Act::Spot(i), _) => {
                n.set_selected(self.app.spot.as_ref().is_some_and(|s| s.on == *i));
                n.set_position_in_set(*i);
            }
            (_, Role::Tab) => n.set_selected(z.on == Some(true)),
            (_, Role::RadioButton) => n.set_toggled((z.on == Some(true)).into()),
            (Act::Menu(_), _) => n.set_has_popup(HasPopup::Menu),
            (Act::Item(path), _) => {
                let open = self.menu.as_ref();
                let rows = open.map_or(&[][..], |m| m.rows_of(&path[..path.len() - 1]));
                if let Some(Row::Sub(..)) = path.last().and_then(|n| rows.get(*n)) {
                    n.set_has_popup(HasPopup::Menu);
                    let on =
                        open.is_some_and(|m| m.opened >= path.len() && m.path.starts_with(path));
                    n.set_expanded(on);
                }
            }
            _ => {
                if let Some(on) = z.on {
                    n.set_toggled(on.into());
                }
            }
        }
        n
    }

    fn dialog_node(&self, d: &Dialog, mut inside: Vec<NodeId>, nodes: &mut Vec<(NodeId, Node)>) {
        let (title, about) = match d {
            Dialog::Name { heading, .. } => (heading.to_string(), String::new()),
            Dialog::DeleteRoadmap { name, body, .. } => {
                (format!("Delete “{name}”?"), body.to_string())
            }
            Dialog::Shortcuts => ("Keyboard Shortcuts".into(), String::new()),
            Dialog::About => (
                "About Roadmap".into(),
                format!("Version {}", env!("CARGO_PKG_VERSION")),
            ),
        };
        if let Dialog::Shortcuts = d {
            let all = SHORTCUTS.iter().flat_map(|s| s.1.iter());
            let all = all.chain(super::ui::MORE_KEYS.1);
            for (n, (what, keys)) in all.enumerate() {
                let id = NodeId(KEYS + n as u64);
                let mut l = node(Role::Label, None, "");
                l.set_value(format!("{what}: {}", keys_shown(keys)));
                nodes.push((id, l));
                inside.insert(n, id);
            }
        }
        let mut n = node(Role::Dialog, None, &title);
        n.set_modal();
        n.add_action(Action::Focus);
        if !about.is_empty() {
            n.set_description(about);
        }
        n.set_children(inside);
        nodes.push((DIALOG, n));
    }

    /// The box that's typed in, with its text, line by line.
    fn field_nodes(&self, z: &Zone, nodes: &mut Vec<(NodeId, Node)>) {
        let (role, name) = match self.focus {
            Focus::Title => (Role::TextInput, "Title"),
            Focus::Body => (Role::MultilineTextInput, "Text"),
            Focus::Name => (Role::TextInput, "Name"),
            _ => (Role::TextInput, "Name a card, or find one"),
        };
        let mut n = node(role, Some(&z.whole), name);
        for a in [
            Action::Focus,
            Action::SetValue,
            Action::ReplaceSelectedText,
            Action::SetTextSelection,
        ] {
            n.add_action(a);
        }
        let s = &self.field.text;
        n.set_value(s.as_str());
        let Some(g) = &self.geo else {
            nodes.push((FIELD, n));
            return;
        };
        // (While something's being composed, the lines are of more than the text.)
        let whole = self.field.composing.is_empty() && self.shown == *s;
        let mut lines: Vec<(usize, f64)> = if whole { g.l.lines() } else { vec![] };
        lines.retain(|l| l.0 <= s.len() && s.is_char_boundary(l.0));
        if lines.is_empty() {
            lines = vec![(0, g.l.size().1)];
        }
        if s.ends_with('\n') && lines.last().is_some_and(|l| l.0 < s.len()) {
            lines.push((s.len(), g.l.size().1));
        }
        let starts: Vec<usize> = lines.iter().map(|l| l.0).collect();
        let all = pieces(s, &starts);
        let id = |i: usize| NodeId(RUNS + i as u64);
        for (i, p) in all.iter().enumerate() {
            let long: usize = p.letters.iter().map(|l| *l as usize).sum();
            let text = &s[p.from..p.from + long];
            let y = if p.line == 0 {
                0.0
            } else {
                lines[p.line - 1].1
            };
            let r = Rect::new(
                g.at.0,
                g.at.1 + y * g.zoom,
                z.whole.w,
                (lines[p.line].1 - y) * g.zoom,
            );
            let mut run = node(Role::TextRun, Some(&r), "");
            run.set_value(text);
            run.set_text_direction(if crate::text::rtl(s) {
                TextDirection::RightToLeft
            } else {
                TextDirection::LeftToRight
            });
            let mut words: Vec<u8> = vec![];
            let (mut at, mut left) = (0, p.letters.iter());
            for (start, _) in text.unicode_word_indices() {
                while at < start {
                    at += *left.next().map_or(&1, |l| l) as usize;
                }
                words.push((p.letters.len() - left.len()) as u8);
            }
            run.set_character_lengths(p.letters.clone());
            run.set_word_starts(words);
            if i > 0 && all[i - 1].line == p.line {
                run.set_previous_on_line(id(i - 1));
            }
            if all.get(i + 1).is_some_and(|o| o.line == p.line) {
                run.set_next_on_line(id(i + 1));
            }
            nodes.push((id(i), run));
        }
        n.set_text_selection(TextSelection {
            anchor: place(&all, self.field.anchor),
            focus: place(&all, self.field.caret),
        });
        n.set_children((0..all.len()).map(id).collect::<Vec<_>>());
        // The row the arrows are on is what's read out.
        if self.focus == Focus::Spot
            && self.rows_used
            && let Some(s) = &self.app.spot
            && let Some(i) = find(&self.zones, &(Act::Spot(s.on), 0))
        {
            n.set_active_descendant(zone_id(&self.zones, i));
        }
        nodes.push((FIELD, n));
    }

    /// Does what a screen reader asks for.
    pub fn asked(&mut self, r: &ActionRequest) {
        let id = r.target_node;
        let zone = (0..self.zones.len()).find(|n| zone_id(&self.zones, *n) == id);
        let card = (self.app.doc.items.iter()).find(|it| card_id(&it.id) == id);
        let card = card.map(|it| it.id.clone());
        if let Some(n) = zone {
            let item = matches!(self.zones[n].act, Act::Item(_));
            if !item && n < self.in_reach() {
                return;
            }
            if !item {
                self.menu = None;
            }
            match (r.action, self.zones[n].act.clone()) {
                (Action::Click, act) => {
                    let at = self.zones[n].r;
                    self.act(act, at);
                }
                (Action::Focus, Act::Item(path)) => {
                    if let Some(m) = &mut self.menu {
                        m.opened = m.opened.min(path.len() - 1);
                        m.path = path;
                    }
                }
                (Action::Focus | Action::ScrollIntoView, _) => self.go_on(n),
                _ => return,
            }
        } else if let Some(id) = card.filter(|_| self.app.dialog.is_none()) {
            self.menu = None;
            match r.action {
                Action::Click | Action::Focus => self.go_to_card(&id),
                Action::ScrollIntoView => self.app.fly_to_item(&id),
                Action::ShowContextMenu => {
                    self.go_to_card(&id);
                    self.menu_by_key();
                }
                _ => return,
            }
        } else if id == CANVAS {
            self.on = None;
        } else if id == FIELD && self.focus != Focus::Canvas {
            match (r.action, &r.data) {
                (Action::Focus, _) => self.on = None,
                (Action::SetValue, Some(ActionData::Value(s))) => {
                    self.field.select_all();
                    self.put_in(s);
                }
                (Action::ReplaceSelectedText, Some(ActionData::Value(s))) => self.put_in(s),
                (Action::SetTextSelection, Some(ActionData::SetTextSelection(t))) => {
                    let Some(g) = &self.geo else { return };
                    let starts: Vec<usize> = g.l.lines().iter().map(|l| l.0).collect();
                    let all = pieces(&self.field.text, &starts);
                    let byte = |p: &TextPosition| {
                        let n = p.node.0.checked_sub(RUNS)? as usize;
                        let p2 = all.get(n)?;
                        let before = p2.letters.iter().take(p.character_index);
                        Some(p2.from + before.map(|l| *l as usize).sum::<usize>())
                    };
                    if let (Some(a), Some(b)) = (byte(&t.anchor), byte(&t.focus)) {
                        self.field.put(a, false);
                        self.field.put(b, true);
                    }
                }
                _ => return,
            }
        } else {
            return;
        }
        self.app.refresh = true;
        self.dirty = true;
        self.settle();
    }
}
