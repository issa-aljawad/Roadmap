//! A roadmap: its cards, the groups they're in, and which cards come after which. Saved
//! as one JSON file per roadmap.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub fn uid() -> String {
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    (0..8)
        .map(|_| CHARS[fastrand::usize(..CHARS.len())] as char)
        .collect()
}

/// Milliseconds since 1970.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// The colours cards and groups can have: id, name, and the colour in exported canvases.
pub const COLORS: &[(&str, &str, u32)] = &[
    ("blue", "Blue", 0x3584e4),
    ("teal", "Teal", 0x2190a4),
    ("green", "Green", 0x3a944a),
    ("yellow", "Yellow", 0xc88800),
    ("orange", "Orange", 0xed5b00),
    ("red", "Red", 0xe62d42),
    ("pink", "Pink", 0xd56199),
    ("purple", "Purple", 0x9141ac),
    ("slate", "Slate", 0x6f8396),
];

/// A colour as red, green, blue in 0–1.
pub fn rgb(hex: u32) -> (f64, f64, f64) {
    (
        ((hex >> 16) & 0xff) as f64 / 255.0,
        ((hex >> 8) & 0xff) as f64 / 255.0,
        (hex & 0xff) as f64 / 255.0,
    )
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    #[default]
    Planned,
    /// This and `Blocked` are only in older files; here they're the same as planned.
    InProgress,
    Done,
    Blocked,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    pub status: Status,
    /// The cards it comes after.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
    /// Where its card sits in the space (top left). None until it's placed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[f64; 2]>,
    /// How its card looks in the space.
    pub kind: CardKind,
    /// The card's own colour (one of `COLORS`), or none for a plain card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A locked card can't be moved or resized.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// The card's width in the space, when it isn't the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The card's height, when it's been set; otherwise it fits its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// An image card's picture: a file in the images folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The picture's shape, its height over its width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<f64>,
    /// Leaves out the label above the card.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_label: bool,
    /// The group it's in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Whatever else its file says, kept as it is: older versions had dates and lanes.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Cards kept together in a named frame. The frame is drawn around wherever they are.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// One of `COLORS`, or none for a plain frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Shown as one small card instead of its cards.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

/// The kinds of card.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CardKind {
    /// A big heading.
    Title,
    /// A title with text under it (the item's notes).
    #[default]
    Description,
    /// A picture (the item's `image`); its title is the label above it.
    Image,
}

impl CardKind {
    pub fn label(self) -> &'static str {
        match self {
            CardKind::Title => "Title",
            CardKind::Description => "Description",
            CardKind::Image => "Image",
        }
    }
}

impl Default for Item {
    fn default() -> Self {
        Item {
            id: uid(),
            title: String::new(),
            notes: String::new(),
            status: Status::Planned,
            after: vec![],
            pos: None,
            kind: CardKind::Description,
            color: None,
            locked: false,
            width: None,
            height: None,
            image: None,
            aspect: None,
            hide_label: false,
            group: None,
            rest: Map::new(),
        }
    }
}

impl Item {
    pub fn is_done(&self) -> bool {
        self.status == Status::Done
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Roadmap {
    pub id: String,
    pub name: String,
    pub created_at: f64,
    pub updated_at: f64,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Where the space was panned to and how far it was zoomed.
    pub camera: crate::space::Camera,
    /// Whatever else its file says, kept as it is (see `Item::rest`).
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Default for Roadmap {
    fn default() -> Self {
        let now = now_ms();
        Roadmap {
            id: uid(),
            name: "New Roadmap".into(),
            created_at: now,
            updated_at: now,
            items: vec![],
            groups: vec![],
            camera: crate::space::Camera::default(),
            rest: Map::new(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkError {
    Same,
    Exists,
    /// The other item already waits for this one, directly or further down.
    Loop,
}

impl Roadmap {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn item_index(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|i| i.id == id)
    }

    pub fn add_item(&mut self, item: Item) -> String {
        let id = item.id.clone();
        self.items.push(item);
        id
    }

    pub fn remove_item(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        for i in &mut self.items {
            i.after.retain(|a| a != id);
        }
    }

    /// A copy just below the original, without its links.
    pub fn duplicate_item(&mut self, id: &str) -> Option<String> {
        let mut copy = self.item(id)?.clone();
        copy.id = uid();
        copy.title = format!("{} (copy)", copy.title);
        copy.after.clear();
        if let Some(p) = &mut copy.pos {
            p[0] += 36.0;
            p[1] += 36.0;
        }
        let new_id = copy.id.clone();
        let at = self.item_index(id).map_or(self.items.len(), |i| i + 1);
        self.items.insert(at, copy);
        Some(new_id)
    }

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: &str) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    pub fn members<'a>(&'a self, group: &'a str) -> impl Iterator<Item = &'a Item> {
        self.items
            .iter()
            .filter(move |i| i.group.as_deref() == Some(group))
    }

    /// Is this card tucked away in a folded group?
    pub fn is_folded(&self, it: &Item) -> bool {
        it.group
            .as_deref()
            .and_then(|g| self.group(g))
            .is_some_and(|g| g.folded)
    }

    /// Puts `ids` in a new group, taking them out of any they were in.
    pub fn add_group(&mut self, name: &str, ids: &[String]) -> String {
        let g = Group {
            id: uid(),
            name: name.to_string(),
            ..Default::default()
        };
        let id = g.id.clone();
        self.groups.push(g);
        for it in &mut self.items {
            if ids.contains(&it.id) {
                it.group = Some(id.clone());
            }
        }
        self.tidy_groups();
        id
    }

    /// The groups all of whose cards are among `ids`.
    pub fn whole_groups(&self, ids: &[String]) -> Vec<Group> {
        self.groups
            .iter()
            .filter(|g| self.members(&g.id).all(|i| ids.contains(&i.id)))
            .filter(|g| self.members(&g.id).next().is_some())
            .cloned()
            .collect()
    }

    /// Drops groups with no cards left, and cards' mentions of groups that are gone.
    pub fn tidy_groups(&mut self) {
        let used: Vec<String> = self.items.iter().filter_map(|i| i.group.clone()).collect();
        self.groups.retain(|g| used.contains(&g.id));
        for it in &mut self.items {
            if it
                .group
                .as_ref()
                .is_some_and(|g| !self.groups.iter().any(|x| x.id == *g))
            {
                it.group = None;
            }
        }
    }

    /// Copies of `cards` moved by `offset`, added at the end. Links between them are
    /// copied too; links to cards outside them only with `keep_outside` (and only to
    /// cards in this roadmap). Cards of one of `groups` get a copy of it. Returns the
    /// new ids, in order.
    pub fn add_copies(
        &mut self,
        cards: &[Item],
        groups: &[Group],
        offset: [f64; 2],
        keep_outside: bool,
    ) -> Vec<String> {
        let ids: std::collections::HashMap<String, String> =
            cards.iter().map(|c| (c.id.clone(), uid())).collect();
        let mut copied = std::collections::HashMap::new();
        for g in groups {
            let id = uid();
            copied.insert(g.id.clone(), id.clone());
            self.groups.push(Group { id, ..g.clone() });
        }
        let mut out = vec![];
        for c in cards {
            let mut copy = c.clone();
            copy.id = ids[&c.id].clone();
            copy.after = c
                .after
                .iter()
                .filter_map(|a| match ids.get(a) {
                    Some(n) => Some(n.clone()),
                    None if keep_outside && self.item(a).is_some() => Some(a.clone()),
                    None => None,
                })
                .collect();
            copy.locked = false;
            copy.group = c.group.as_ref().and_then(|g| copied.get(g).cloned());
            if let Some(p) = &mut copy.pos {
                p[0] += offset[0];
                p[1] += offset[1];
            }
            out.push(copy.id.clone());
            self.items.push(copy);
        }
        out
    }

    /// Draws `id` above every other card.
    pub fn bring_to_front(&mut self, id: &str) {
        if let Some(i) = self.item_index(id) {
            let it = self.items.remove(i);
            self.items.push(it);
        }
    }

    /// Does `id` wait for `other`, directly or through other items?
    pub fn waits_for(&self, id: &str, other: &str) -> bool {
        let mut seen: Vec<&str> = vec![];
        let mut todo: Vec<&str> = vec![id];
        while let Some(cur) = todo.pop() {
            if seen.contains(&cur) {
                continue;
            }
            seen.push(cur);
            if let Some(item) = self.item(cur) {
                for a in &item.after {
                    if a == other {
                        return true;
                    }
                    todo.push(a);
                }
            }
        }
        false
    }

    /// `to` waits for `from` from now on.
    pub fn link(&mut self, from: &str, to: &str) -> Result<(), LinkError> {
        if from == to {
            return Err(LinkError::Same);
        }
        if self
            .item(to)
            .is_some_and(|t| t.after.iter().any(|a| a == from))
        {
            return Err(LinkError::Exists);
        }
        if self.waits_for(from, to) {
            return Err(LinkError::Loop);
        }
        match self.item_mut(to) {
            Some(t) => {
                t.after.push(from.to_string());
                Ok(())
            }
            None => Err(LinkError::Same),
        }
    }

    pub fn unlink(&mut self, from: &str, to: &str) {
        if let Some(t) = self.item_mut(to) {
            t.after.retain(|a| a != from);
        }
    }

    /// Every pair (prerequisite, item that waits for it).
    pub fn links(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        for i in &self.items {
            for a in &i.after {
                if self.item(a).is_some() {
                    out.push((a.clone(), i.id.clone()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Roadmap {
        let mut r = Roadmap::default();
        for id in ["a", "b", "c"] {
            r.add_item(Item {
                id: id.into(),
                title: id.into(),
                ..Default::default()
            });
        }
        r.link("a", "b").unwrap();
        r.link("b", "c").unwrap();
        r
    }

    #[test]
    fn links_refuse_loops() {
        let mut r = sample();
        assert_eq!(r.link("c", "a"), Err(LinkError::Loop));
        assert_eq!(r.link("a", "b"), Err(LinkError::Exists));
        assert_eq!(r.link("a", "a"), Err(LinkError::Same));
        assert!(r.link("a", "c").is_ok());
        assert!(r.waits_for("c", "a"));
    }

    #[test]
    fn removing_cleans_links() {
        let mut r = sample();
        r.remove_item("b");
        assert!(r.item("c").unwrap().after.is_empty());
        assert!(r.links().is_empty());
    }

    #[test]
    fn copies_keep_the_links_between_them() {
        let mut r = sample();
        let ids: Vec<String> = r.items.iter().take(2).map(|i| i.id.clone()).collect();
        r.link(&ids[0], &ids[1]).ok();
        let cards: Vec<Item> = r.items.iter().take(2).cloned().collect();
        let before = r.items.len();
        let new = r.add_copies(&cards, &[], [10.0, 0.0], false);
        assert_eq!(r.items.len(), before + 2);
        assert_eq!(r.item(&new[1]).unwrap().after, vec![new[0].clone()]);
        assert!(r.item(&new[0]).unwrap().after.is_empty());
        r.bring_to_front(&ids[0]);
        assert_eq!(r.items.last().unwrap().id, ids[0]);
    }

    #[test]
    fn groups_come_and_go_with_their_cards() {
        let mut r = sample();
        let ab = ["a".to_string(), "b".to_string()];
        let g = r.add_group("Phase 1", &ab);
        assert_eq!(r.members(&g).count(), 2);
        assert_eq!(r.whole_groups(&ab).len(), 1);
        assert!(r.whole_groups(&ab[..1]).is_empty());
        // Copying a whole group makes another; its copies aren't in the first.
        let cards: Vec<Item> = r.members(&g).cloned().collect();
        let groups = r.whole_groups(&ab);
        let new = r.add_copies(&cards, &groups, [0.0, 0.0], false);
        assert_eq!(r.groups.len(), 2);
        assert_ne!(r.item(&new[0]).unwrap().group, Some(g.clone()));
        // A group with no cards left goes.
        r.remove_item("a");
        r.remove_item("b");
        r.tidy_groups();
        assert!(r.group(&g).is_none());
        assert_eq!(r.groups.len(), 1);
        let back: Roadmap = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn files_keep_what_older_versions_stored() {
        let old = r#"{"id":"r","name":"Old","createdAt":1.0,"updatedAt":2.0,
            "lanes":[{"id":"l","name":"Work","color":"blue"}],
            "items":[{"id":"a","lane":"l","title":"A","start":"2026-11-23","days":5,
                "status":"in-progress","progress":40,"kind":"title","pos":[1.0,2.5]}],
            "view":{"pxPerDay":14.0,"origin":20780.5}}"#;
        let r: Roadmap = serde_json::from_str(old).unwrap();
        assert_eq!(
            (r.items[0].title.as_str(), r.items[0].status),
            ("A", Status::InProgress)
        );
        let (old, new): (Value, Value) = (
            serde_json::from_str(old).unwrap(),
            serde_json::to_value(&r).unwrap(),
        );
        for key in ["lanes", "view"] {
            assert_eq!(new[key], old[key]);
        }
        for (key, was) in old["items"][0].as_object().unwrap() {
            assert_eq!(&new["items"][0][key], was, "{key}");
        }
    }
}
