//! How far along a roadmap is, from its cards' ticks and wires: how many steps are done,
//! which come next, and how each heading's own steps add up.
//!
//! Description cards are steps. A title card is a heading over the steps that follow it,
//! up to the next title card, and is done when they are; one with no steps of its own
//! ("Launch") is a step itself. Pictures aren't steps: the steps before one lead on
//! through it, as they do through a heading.

use crate::model::{CardKind, Roadmap};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Counts towards the roadmap's progress.
    pub step: bool,
    /// Ticked, or a heading whose steps all are.
    pub done: bool,
    /// A step not done yet, with everything before it done.
    pub next: bool,
    /// A heading's steps: (done, all). (0, 0) for other cards.
    pub section: (usize, usize),
}

impl Progress {
    /// Can it be ticked? (A heading follows its steps.)
    pub fn tickable(&self, kind: CardKind) -> bool {
        kind != CardKind::Image && self.section.1 == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// One for each of the roadmap's cards, in their order.
    pub cards: Vec<Progress>,
    pub done: usize,
    pub steps: usize,
    pub next: usize,
}

impl Plan {
    /// "3 of 7 done", or how many cards there are when none of them is a step.
    pub fn summary(&self) -> String {
        match (self.steps, self.cards.len()) {
            (0, 0) => "No cards yet".into(),
            (0, 1) => "1 card".into(),
            (0, n) => format!("{n} cards"),
            (s, _) => format!("{} of {s} done", self.done),
        }
    }

    pub fn fraction(&self) -> f64 {
        self.done as f64 / self.steps.max(1) as f64
    }
}

pub fn plan(r: &Roadmap) -> Plan {
    let n = r.items.len();
    let index: HashMap<&str, usize> = r
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.id.as_str(), i))
        .collect();
    let before: Vec<Vec<usize>> = r
        .items
        .iter()
        .map(|it| {
            it.after
                .iter()
                .filter_map(|a| index.get(a.as_str()).copied())
                .collect()
        })
        .collect();
    let mut after: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, b) in before.iter().enumerate() {
        for &a in b {
            after[a].push(i);
        }
    }

    let mut cards = vec![Progress::default(); n];
    for (i, it) in r.items.iter().enumerate() {
        let linked = !before[i].is_empty() || !after[i].is_empty();
        match it.kind {
            CardKind::Image => {}
            CardKind::Description => {
                cards[i].step = true;
                cards[i].done = it.is_done();
            }
            CardKind::Title => {
                let mut seen = vec![false; n];
                let mut todo = after[i].clone();
                let (mut done, mut all) = (0, 0);
                while let Some(k) = todo.pop() {
                    if std::mem::replace(&mut seen[k], true) || k == i {
                        continue;
                    }
                    match r.items[k].kind {
                        CardKind::Title => continue,
                        CardKind::Description => {
                            all += 1;
                            done += r.items[k].is_done() as usize;
                        }
                        CardKind::Image => {}
                    }
                    todo.extend(&after[k]);
                }
                let c = &mut cards[i];
                c.section = (done, all);
                // A title on its own is just a label, unless it's been ticked.
                c.step = all == 0 && (linked || it.is_done());
                c.done = if all > 0 { done == all } else { it.is_done() };
            }
        }
    }

    // Whether what comes after card i may start.
    fn clear(
        i: usize,
        cards: &[Progress],
        before: &[Vec<usize>],
        memo: &mut [Option<bool>],
    ) -> bool {
        if cards[i].step {
            return cards[i].done;
        }
        if let Some(c) = memo[i] {
            return c;
        }
        // Were there a loop (only in a file edited by hand), it holds nothing up.
        memo[i] = Some(true);
        let c = before[i].iter().all(|&b| clear(b, cards, before, memo));
        memo[i] = Some(c);
        c
    }
    let mut memo = vec![None; n];
    for i in 0..n {
        let linked = !before[i].is_empty() || !after[i].is_empty();
        let next = linked
            && cards[i].step
            && !cards[i].done
            && before[i]
                .iter()
                .all(|&b| clear(b, &cards, &before, &mut memo));
        cards[i].next = next;
    }
    Plan {
        done: cards.iter().filter(|c| c.step && c.done).count(),
        steps: cards.iter().filter(|c| c.step).count(),
        next: cards.iter().filter(|c| c.next).count(),
        cards,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Status};

    /// Cards named by letter: capitals are titles, "i" a picture, the rest steps.
    fn map(ids: &str, links: &[(&str, &str)], done: &str) -> (Roadmap, Plan) {
        let mut r = Roadmap::default();
        for c in ids.chars() {
            r.add_item(Item {
                id: c.to_string(),
                kind: match c {
                    'i' => CardKind::Image,
                    c if c.is_uppercase() => CardKind::Title,
                    _ => CardKind::Description,
                },
                status: if done.contains(c) {
                    Status::Done
                } else {
                    Status::Planned
                },
                ..Default::default()
            });
        }
        for (a, b) in links {
            r.link(a, b).unwrap();
        }
        let p = plan(&r);
        (r, p)
    }

    fn next(r: &Roadmap, p: &Plan) -> String {
        r.items
            .iter()
            .zip(&p.cards)
            .filter(|(_, c)| c.next)
            .map(|(i, _)| i.id.as_str())
            .collect()
    }

    #[test]
    fn next_is_whatever_has_everything_before_it_done() {
        let links = [("A", "b"), ("A", "c"), ("b", "d"), ("c", "d"), ("d", "Z")];
        let (r, p) = map("AbcdZ", &links, "");
        assert_eq!(next(&r, &p), "bc");
        assert_eq!((p.done, p.steps), (0, 4)); // A is a heading, Z a step
        let (r, p) = map("AbcdZ", &links, "b");
        assert_eq!(next(&r, &p), "c");
        assert_eq!(p.cards[0].section, (1, 3));
        assert_eq!(p.summary(), "1 of 4 done");
        let (r, p) = map("AbcdZ", &links, "bcd");
        assert_eq!(next(&r, &p), "Z");
        assert!(p.cards[0].done);
    }

    #[test]
    fn headings_and_pictures_pass_on_what_is_before_them() {
        let links = [("A", "b"), ("b", "B"), ("B", "i"), ("i", "c")];
        let (r, p) = map("AbBic", &links, "");
        assert_eq!(next(&r, &p), "b");
        assert_eq!((p.cards[0].section, p.cards[2].section), ((0, 1), (0, 1)));
        let (r, p) = map("AbBic", &links, "b");
        assert_eq!(next(&r, &p), "c");
    }

    #[test]
    fn loose_cards_are_never_next() {
        let (r, p) = map("Ab", &[], "");
        assert_eq!(next(&r, &p), "");
        assert_eq!(p.steps, 1); // the title is only a label
        assert_eq!(map("", &[], "").1.summary(), "No cards yet");
        assert_eq!(map("i", &[], "").1.summary(), "1 card");
    }
}
