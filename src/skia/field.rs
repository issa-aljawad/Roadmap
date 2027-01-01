//! What happens in a text box: the caret, the selection, and typing.

use unicode_segmentation::UnicodeSegmentation;

/// A way for the caret to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Back,
    Forward,
    WordBack,
    WordForward,
    /// To the start, or the end, of everything.
    Start,
    End,
}

/// What kind of change was last made: the same kind again is undone along with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Change {
    #[default]
    None,
    Type,
    Delete,
}

/// The text box that has the keyboard. Places in the text are in bytes, always between
/// whole letters.
#[derive(Clone, Debug, Default)]
pub struct Field {
    pub text: String,
    pub caret: usize,
    /// Where the selection started; it's as far as the caret.
    pub anchor: usize,
    /// What's being put together with an input method, shown at the caret.
    pub composing: String,
    last: Change,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
}

impl Field {
    /// A box with `text` in it, all of it selected or with the caret at its end.
    pub fn new(text: &str, all: bool) -> Field {
        Field {
            text: text.to_string(),
            caret: text.len(),
            anchor: if all { 0 } else { text.len() },
            ..Default::default()
        }
    }

    /// Takes on `text` when it was changed from elsewhere.
    pub fn follow(&mut self, text: &str) {
        if self.text != text {
            self.text = text.to_string();
            self.caret = self.whole(self.caret);
            self.anchor = self.whole(self.anchor);
        }
    }

    /// The nearest place between letters at or before `i`.
    fn whole(&self, i: usize) -> usize {
        if i >= self.text.len() {
            return self.text.len();
        }
        let starts = self.text.grapheme_indices(true).map(|(n, _)| n);
        starts.take_while(|n| *n <= i).last().unwrap_or(0)
    }

    pub fn selected(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn selected_text(&self) -> &str {
        let (a, b) = self.selected();
        &self.text[a..b]
    }

    fn to(&self, from: usize, go: Go) -> usize {
        let (before, after) = self.text.split_at(from);
        match go {
            Go::Back => from - before.graphemes(true).next_back().map_or(0, str::len),
            Go::Forward => from + after.graphemes(true).next().map_or(0, str::len),
            Go::WordBack => before.unicode_word_indices().next_back().map_or(0, |w| w.0),
            // (To the start of the word after this one.)
            Go::WordForward => {
                let mut words = self.text.unicode_word_indices().map(|w| w.0);
                words.find(|w| *w > from).unwrap_or(self.text.len())
            }
            Go::Start => 0,
            Go::End => self.text.len(),
        }
    }

    /// Moves the caret, selecting on the way when `select`.
    pub fn go(&mut self, go: Go, select: bool) {
        let (a, b) = self.selected();
        let at = match go {
            // Letting go of a selection goes to its edge.
            Go::Back if !select && a != b => a,
            Go::Forward if !select && a != b => b,
            _ => self.to(self.caret, go),
        };
        self.put(at, select);
    }

    /// Puts the caret at `at`.
    pub fn put(&mut self, at: usize, select: bool) {
        self.caret = self.whole(at);
        if !select {
            self.anchor = self.caret;
        }
        self.last = Change::None;
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.last = Change::None;
    }

    /// Selects the word at `at`.
    pub fn select_word(&mut self, at: usize) {
        let words = self.text.split_word_bound_indices();
        if let Some((n, w)) = words.take_while(|w| w.0 <= at).last() {
            self.anchor = n;
            self.caret = n + w.len();
        }
    }

    fn keep(&mut self, change: Change) {
        if change == Change::None || self.last != change {
            self.undo.push((self.text.clone(), self.caret));
        }
        self.redo.clear();
        self.last = change;
    }

    /// Puts `s` in place of the selection.
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.selected();
        // A word at a time can be undone.
        let typed = s.chars().count() == 1 && !s.contains(char::is_whitespace);
        self.keep(if typed && a == b {
            Change::Type
        } else {
            Change::None
        });
        self.text.replace_range(a..b, s);
        self.caret = a + s.len();
        self.anchor = self.caret;
    }

    /// Deletes the selection, or as far as `go` says when there's none.
    pub fn delete(&mut self, go: Go) {
        let (mut a, mut b) = self.selected();
        let one = a == b;
        if one {
            let to = self.to(self.caret, go);
            (a, b) = (to.min(self.caret), to.max(self.caret));
        }
        if a == b {
            return;
        }
        self.keep(if one { Change::Delete } else { Change::None });
        self.text.replace_range(a..b, "");
        self.caret = a;
        self.anchor = a;
    }

    pub fn step_back(&mut self, redo: bool) {
        let now = (self.text.clone(), self.caret);
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some((text, caret)) = from.pop() {
            to.push(now);
            self.text = text;
            self.caret = caret;
            self.anchor = caret;
        }
        self.last = Change::None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_typed_deleted_and_undone() {
        let mut f = Field::new("Plan", true);
        f.insert("M");
        f.insert("a");
        f.insert("p");
        assert_eq!((f.text.as_str(), f.caret), ("Map", 3));
        f.delete(Go::Back);
        assert_eq!(f.text, "Ma");
        f.step_back(false);
        assert_eq!(f.text, "Map");
        f.step_back(false);
        f.step_back(false);
        assert_eq!(f.text, "Plan");
        f.step_back(true);
        assert_eq!(f.text, "M");
    }

    #[test]
    fn the_caret_goes_by_whole_letters_and_words() {
        let mut f = Field::new("Café 👩‍👧 تصميم الصفحة", false);
        f.go(Go::WordBack, false);
        assert_eq!(&f.text[f.caret..], "الصفحة");
        f.go(Go::Start, false);
        for _ in 0..6 {
            f.go(Go::Forward, false);
        }
        assert!(f.text[f.caret..].starts_with(" تصميم"));
        f.delete(Go::Back);
        assert_eq!(f.text, "Café  تصميم الصفحة");
        f.go(Go::End, true);
        assert_eq!(f.selected_text(), " تصميم الصفحة");
        f.select_word(2);
        assert_eq!(f.selected_text(), "Café");
        f.follow("Ca");
        assert_eq!(f.selected(), (0, 2));
    }
}
