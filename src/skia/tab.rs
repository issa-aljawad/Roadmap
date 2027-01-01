//! Getting at everything with the keys alone: Tab goes round the buttons, the arrows along
//! them, and Alt with the arrows from card to card.

use super::pen::{Act, Menu, Zone};
use super::ui::{Focus, Key, Ui};
use crate::app::{Cmd, Dialog, Panel};
use crate::gfx::Rect;
use crate::space::{self, Sel};

/// A control: what it does, and which it is of those that do the same.
pub type On = (Act, usize);

pub fn find(zones: &[Zone], (act, nth): &On) -> Option<usize> {
    let all = zones.iter().enumerate().filter(|(_, z)| z.act == *act);
    all.map(|(n, _)| n).nth(*nth)
}

pub fn name_of(zones: &[Zone], n: usize) -> On {
    let act = zones[n].act.clone();
    let nth = zones[..n].iter().filter(|z| z.act == act).count();
    (act, nth)
}

/// What the arrows go along, when it's a set of the same kind of thing.
fn kind(z: &Zone) -> Option<(u8, bool)> {
    let n = match &z.act {
        Act::Map(_) => 0,
        Act::Do(Cmd::SetTheme(_)) => 1,
        Act::Do(Cmd::SetColor(_)) => 2,
        Act::Do(Cmd::Align(_)) => 3,
        _ => return None,
    };
    Some((n, z.listed))
}

impl Ui {
    /// Where the controls that can be used now start: with a dialog open, only its own can.
    pub fn in_reach(&self) -> usize {
        if self.app.dialog.is_none() {
            return 0;
        }
        let (w, h) = self.size;
        let over = |z: &Zone| z.act == Act::Nothing && z.whole.w >= w && z.whole.h >= h;
        self.zones.iter().rposition(over).map_or(0, |n| n + 1)
    }

    /// The controls Tab stops at.
    fn stops(&self) -> Vec<usize> {
        let modal = self.app.dialog.is_some();
        let stop = |n: &usize| match self.zones[*n].act {
            Act::Nothing | Act::Frame(_) | Act::Item(_) => false,
            Act::Field => modal,
            _ => true,
        };
        (self.in_reach()..self.zones.len()).filter(stop).collect()
    }

    /// The control the keys are on.
    pub fn on_now(&self) -> Option<usize> {
        let n = find(&self.zones, self.on.as_ref()?)?;
        (n >= self.in_reach()).then_some(n)
    }

    /// Puts the keys on a control.
    pub fn go_on(&mut self, n: usize) {
        self.on = (self.zones[n].act != Act::Field).then(|| name_of(&self.zones, n));
        self.ring = true;
        self.dirty = true;
        // Into sight, when it's in a list.
        let z = &self.zones[n];
        if z.listed && self.list.drawn {
            let (r, l) = (z.whole, self.list.r);
            let by = (r.bottom() - l.bottom()).max(0.0) + (r.y - l.y).min(0.0);
            self.list.by = (self.list.by + by).clamp(0.0, self.list.most);
        }
    }

    /// On to the next control, or back to the one before. The canvas comes after the last.
    fn tab(&mut self, back: bool) {
        let stops = self.stops();
        let modal = self.app.dialog.is_some();
        let now = self.on_now().or_else(|| {
            let typing = modal && self.focus == Focus::Name;
            let field = || self.zones.iter().rposition(|z| z.act == Act::Field);
            typing.then(field).flatten()
        });
        let to = match (now.and_then(|n| stops.iter().position(|s| *s == n)), back) {
            (None, false) => stops.first(),
            (None, true) => stops.last(),
            (Some(i), false) => stops.get(i + 1),
            (Some(i), true) => i.checked_sub(1).and_then(|i| stops.get(i)),
        };
        let round = if back { stops.last() } else { stops.first() };
        match to.or(round.filter(|_| modal)) {
            Some(n) => self.go_on(*n),
            None => {
                self.on = None;
                self.dirty = true;
            }
        }
    }

    /// Keys for going round the controls and using them. False when the key isn't for that.
    pub fn control_key(&mut self, k: &Key) -> bool {
        let modal = self.app.dialog.is_some();
        let free = self.focus == Focus::Canvas || modal;
        if !free || k.mods.ctrl {
            return false;
        }
        if k.code == 0x09 && !k.alt {
            self.tab(k.mods.shift);
            return true;
        }
        if !modal && (k.code == 0x5D || (k.code == 0x79 && k.mods.shift)) {
            return self.menu_by_key();
        }
        let arrow = (0x25..=0x28).contains(&k.code);
        if k.alt {
            if arrow && !modal {
                self.step_card(k.code);
            }
            return arrow && !modal;
        }
        // The list of shortcuts has nothing to stop at, but it can be longer than the room.
        if arrow && matches!(self.app.dialog, Some(Dialog::Shortcuts)) && self.list.drawn {
            let by = if k.code >= 0x27 { 52.0 } else { -52.0 };
            self.list.by = (self.list.by + by).clamp(0.0, self.list.most);
            self.dirty = true;
            return true;
        }
        let Some(n) = self.on_now() else { return false };
        match k.code {
            0x0D | 0x20 => {
                let (act, r) = (self.zones[n].act.clone(), self.zones[n].r);
                self.act(act, r);
                // A menu opened with the keys starts at its first row.
                if let Some(m) = &mut self.menu {
                    m.path = vec![0];
                }
                true
            }
            0x25..=0x28 => {
                let same = kind(&self.zones[n]);
                let mut all = self.stops();
                all.retain(|i| same.is_none() || kind(&self.zones[*i]) == same);
                let i = all.iter().position(|i| *i == n).unwrap_or(0);
                let to = if k.code >= 0x27 {
                    (i + 1).min(all.len() - 1)
                } else {
                    i.saturating_sub(1)
                };
                // (In a dialog, that may be its text box.)
                if self.zones[all[to]].act != Act::Field {
                    self.go_on(all[to]);
                }
                true
            }
            0x1B => {
                let open = modal || self.app.panel.is_some();
                self.on = None;
                self.dirty = true;
                !open
            }
            // What's typed isn't for the text box while a button has the keys.
            _ => modal,
        }
    }

    /// Puts the keys in the panel that was just opened with them.
    pub fn enter_panel(&mut self) {
        let Some(p) = self.enter.take().filter(|p| self.app.panel == Some(*p)) else {
            return;
        };
        let act = match p {
            Panel::Maps => Act::Map(self.app.doc.id.clone()),
            Panel::Themes => Act::Do(Cmd::SetTheme(self.app.pal.theme)),
        };
        if let Some(n) = self.zones.iter().rposition(|z| z.act == act) {
            self.go_on(n);
        }
    }

    /// The selected card's menu.
    pub fn menu_by_key(&mut self) -> bool {
        let Some(r) = self.app.selected_item().and_then(|id| self.card_rect(&id)) else {
            return false;
        };
        self.open_menu(Menu::Card, Rect::new(r.x, r.y, r.w.min(200.0), r.h));
        if let Some(m) = &mut self.menu {
            m.path = vec![0];
        }
        true
    }

    // ---------- Cards ----------

    /// Where a card is in the window. None when it's folded away.
    pub fn card_rect(&self, id: &str) -> Option<Rect> {
        let it = self.app.doc.item(id)?;
        if self.app.doc.is_folded(it) {
            return None;
        }
        let r = self.app.cam.screen_rect(&space::rect(it)?);
        let at = self.canvas();
        Some(Rect::new(r.x + at.x, r.y + at.y, r.w, r.h))
    }

    /// Selects a card, and brings it into view.
    pub fn go_to_card(&mut self, id: &str) {
        self.on = None;
        self.app.close_spot();
        self.app.close_editor();
        self.app.set_picked(vec![id.to_string()]);
        let c = self.canvas();
        let seen = self.card_rect(id).is_some_and(|r| {
            r.x >= c.x && r.y >= c.y && r.right() <= c.right() && r.bottom() <= c.bottom()
        });
        if !seen {
            self.app.fly_to_item(id);
        }
        self.app.refresh = true;
    }

    /// Selects the nearest card in the direction of an arrow key.
    fn step_card(&mut self, arrow: u32) {
        let (dx, dy) = [(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)][(arrow - 0x25) as usize];
        let now = self.app.selected_item().and_then(|id| {
            let r = self.app.doc.item(&id).and_then(space::rect)?;
            Some((id, (r.x + r.w / 2.0, r.mid_y())))
        });
        let doc = &self.app.doc;
        let all = doc.items.iter().filter(|it| !doc.is_folded(it));
        let all = all.filter_map(|it| space::rect(it).map(|r| (it, r)));
        let far = all.filter_map(|(it, r)| match &now {
            // With none selected yet, the first one: at the top, then at the left.
            None => Some((it, r.y * 4.0 + r.x)),
            Some((id, (x, y))) => {
                let (x, y) = (r.x + r.w / 2.0 - x, r.mid_y() - y);
                let (along, aside) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
                // What's mostly to the side is for the other arrows.
                let fits = it.id != *id && along > 1.0 && aside <= along * 4.0;
                fits.then_some((it, along + aside * 2.0))
            }
        });
        let to = far
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|f| f.0.id.clone());
        if let Some(id) = to {
            debug_assert!(self.app.sel != Sel::Item(id.clone()));
            self.go_to_card(&id);
        }
    }
}
